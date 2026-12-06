use super::catalog::{parse_release, pick_asset, release_url, EmuDef, Release, CATALOG};
use super::install::installed_version;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Mutex;

pub const CACHE_TTL_SECS: u64 = 6 * 3600;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct EmuStatus {
    pub id: String,
    pub name: String,
    pub system: String,
    pub installed: Option<String>,
    pub latest: Option<String>,
    /// false only when the latest release is known and has no Windows asset.
    pub has_asset: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct EmuReport {
    pub emulators: Vec<EmuStatus>,
    pub error: Option<String>,
}

#[derive(Serialize, Deserialize, Default)]
struct Cache {
    fetched_at: u64,
    releases: HashMap<String, Release>,
}

/// The cache without emulators that have no online source: older versions stored a download for them.
fn load(cache_path: &Path) -> Cache {
    let mut cache: Cache = std::fs::read(cache_path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    cache.releases.retain(|id, _| super::catalog::find(id).is_none_or(|d| !d.repo.is_empty()));
    cache
}

/// Latest releases per emulator id. A cache younger than 6 h is used as is; otherwise GitHub is asked
/// (fetch gets the API URL). Failures keep the cached entries and return an error text.
pub fn latest_releases(
    cache_path: &Path,
    now: u64,
    fetch: &dyn Fn(&str) -> Result<String, String>,
) -> (HashMap<String, Release>, Option<String>) {
    let mut cache = load(cache_path);
    if !cache.releases.is_empty() && now.saturating_sub(cache.fetched_at) < CACHE_TTL_SECS {
        return (cache.releases, None);
    }
    let mut failed = false;
    let mut any_ok = false;
    for def in CATALOG.iter().filter(|d| !d.repo.is_empty()) {
        let url = release_url(def);
        match fetch(&url).ok().and_then(|json| parse_release(&json)) {
            Some(r) => {
                cache.releases.insert(def.id.to_string(), r);
                any_ok = true;
            }
            None => failed = true,
        }
    }
    // Offline: keep the old timestamp so the next open retries. Partial results still count as checked.
    if any_ok {
        cache.fetched_at = now;
        if let Some(dir) = cache_path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = serde_json::to_vec(&cache).map(|b| std::fs::write(cache_path, b));
    }
    (cache.releases, failed.then(|| "Update-Prüfung nicht möglich".to_string()))
}

/// Emulators without an online source only show up once the user installed them.
pub fn statuses(root: &Path, latest: &HashMap<String, Release>) -> Vec<EmuStatus> {
    CATALOG
        .iter()
        .map(|def| {
            let release = latest.get(def.id);
            EmuStatus {
                id: def.id.into(),
                name: def.name.into(),
                system: def.system.into(),
                installed: installed_version(root, def.id),
                latest: release.map(|r| r.tag_name.clone()),
                has_asset: release.is_none_or(|r| pick_asset(def, r).is_some()),
            }
        })
        .filter(|s| s.installed.is_some() || super::catalog::find(&s.id).is_some_and(|d| !d.repo.is_empty()))
        .collect()
}

/// Release of one emulator: from the cache, else fetched alone (a partial update check or an
/// exhausted rate limit must not block installing it for 6 h). Adds it to the cache.
pub fn release_for(cache_path: &Path, def: &EmuDef, fetch: &dyn Fn(&str) -> Result<String, String>) -> Option<Release> {
    let mut cache = load(cache_path);
    if let Some(r) = cache.releases.get(def.id) {
        return Some(r.clone());
    }
    if def.repo.is_empty() {
        return None; // installed by the user, no online source
    }
    let url = release_url(def);
    let release = parse_release(&fetch(&url).ok()?)?;
    cache.releases.insert(def.id.to_string(), release.clone());
    if let Some(dir) = cache_path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = serde_json::to_vec(&cache).map(|b| std::fs::write(cache_path, b));
    Some(release)
}

/// Cached releases without asking GitHub (for the fast local listing).
pub fn read_cache(cache_path: &Path) -> HashMap<String, Release> {
    load(cache_path).releases
}

fn agent(timeout: std::time::Duration) -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(timeout)).build().into()
}

/// GitHub API GET (JSON text).
pub fn github_get(url: &str) -> Result<String, String> {
    agent(std::time::Duration::from_secs(15))
        .get(url)
        .header("User-Agent", "claw-launcher")
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| e.to_string())?
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())
}

/// Streams a release asset into memory with progress (done, total); capped at 1 GB.
pub fn download(url: &str, progress: &mut dyn FnMut(u64, u64)) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let mut resp = agent(std::time::Duration::from_secs(30 * 60))
        .get(url)
        .header("User-Agent", "claw-launcher")
        .call()
        .map_err(|e| format!("Download fehlgeschlagen: {e}"))?;
    let total = resp.headers().get("content-length").and_then(|v| v.to_str().ok()?.parse().ok()).unwrap_or(0);
    let mut reader = resp.body_mut().with_config().limit(1 << 30).reader();
    let mut bytes = Vec::with_capacity(total as usize);
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("Download abgebrochen: {e}"))?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&buf[..n]);
        progress(bytes.len() as u64, total);
    }
    Ok(bytes)
}

/// One running install per emulator id.
#[derive(Default)]
pub struct InstallLocks(Mutex<HashSet<String>>);

pub struct LockGuard<'a> {
    locks: &'a InstallLocks,
    id: String,
}

impl InstallLocks {
    pub fn try_lock(&self, id: &str) -> Option<LockGuard<'_>> {
        let inserted = self.0.lock().unwrap_or_else(|e| e.into_inner()).insert(id.to_string());
        inserted.then(|| LockGuard { locks: self, id: id.to_string() })
    }
}

impl Drop for LockGuard<'_> {
    fn drop(&mut self) {
        self.locks.0.lock().unwrap_or_else(|e| e.into_inner()).remove(&self.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::emulators::archive::tests::tmp;
    use std::cell::Cell;

    const CEMU: &str = r#"{"tag_name":"v2.6","assets":[{"name":"cemu-2.6-windows-x64.zip","browser_download_url":"https://x/c.zip","size":1}]}"#;

    #[test]
    fn fresh_cache_skips_fetch() {
        let d = tmp("svc-fresh");
        let calls = Cell::new(0);
        let fetch = |_: &str| -> Result<String, String> {
            calls.set(calls.get() + 1);
            Ok(CEMU.into())
        };
        let (first, err) = latest_releases(&d.join("latest.json"), 1_000_000, &fetch);
        assert_eq!(err, None);
        assert_eq!(first["cemu"].tag_name, "v2.6");
        let n = calls.get();
        let (second, _) = latest_releases(&d.join("latest.json"), 1_000_000 + 100, &fetch);
        assert_eq!(calls.get(), n);
        assert_eq!(second.len(), first.len());
    }

    #[test]
    fn stale_cache_used_when_offline() {
        let d = tmp("svc-stale");
        latest_releases(&d.join("latest.json"), 1_000_000, &|_| Ok(CEMU.into()));
        let (r, err) = latest_releases(&d.join("latest.json"), 1_000_000 + CACHE_TTL_SECS + 1, &|_| Err("offline".into()));
        assert_eq!(r["cemu"].tag_name, "v2.6");
        assert_eq!(err.as_deref(), Some("Update-Prüfung nicht möglich"));
    }

    #[test]
    fn missing_id_fetched_individually() {
        let d = tmp("svc-single");
        let cache = d.join("latest.json");
        latest_releases(&cache, 1_000_000, &|url| if url.contains("Cemu") { Ok(CEMU.into()) } else { Err("rate limit".into()) });
        let urls = std::cell::RefCell::new(vec![]);
        let xemu = r#"{"tag_name":"v0.8","assets":[{"name":"xemu-0.8-windows-x86_64.zip","browser_download_url":"https://x/x.zip","size":1}]}"#;
        let fetch = |url: &str| -> Result<String, String> {
            urls.borrow_mut().push(url.to_string());
            Ok(xemu.into())
        };
        let r = release_for(&cache, crate::emulators::catalog::find("xemu").unwrap(), &fetch).unwrap();
        assert_eq!(r.tag_name, "v0.8");
        assert_eq!(*urls.borrow(), ["https://api.github.com/repos/xemu-project/xemu/releases/latest"]);
        let cached = read_cache(&cache);
        assert_eq!(cached["xemu"].tag_name, "v0.8");
        assert_eq!(cached["cemu"].tag_name, "v2.6");
        // Cached now: no second request.
        release_for(&cache, crate::emulators::catalog::find("xemu").unwrap(), &fetch).unwrap();
        assert_eq!(urls.borrow().len(), 1);
    }

    /// Older versions cached a download for Eden: it must neither be offered nor installed, but Eden still shows up.
    #[test]
    fn cached_download_without_online_source_is_ignored() {
        let d = tmp("svc-nosource");
        let cache = d.join("latest.json");
        std::fs::write(&cache, r#"{"fetched_at":1,"releases":{"eden":{"tag_name":"v9","assets":[]}}}"#).unwrap();
        std::fs::create_dir_all(d.join("eden")).unwrap();
        std::fs::write(d.join("eden").join("installed.json"), r#"{"version":"v8"}"#).unwrap();
        assert_eq!(release_for(&cache, crate::emulators::catalog::find("eden").unwrap(), &|_| panic!("no request")), None);
        let s = statuses(&d, &read_cache(&cache));
        let eden = s.iter().find(|e| e.id == "eden").unwrap();
        assert_eq!((eden.installed.as_deref(), eden.latest.as_deref()), (Some("v8"), None));
    }

    #[test]
    fn statuses_report_installed_and_latest() {
        let root = tmp("svc-status");
        std::fs::create_dir_all(root.join("cemu")).unwrap();
        std::fs::write(root.join("cemu").join("installed.json"), r#"{"version":"v2.5"}"#).unwrap();
        let mut latest = HashMap::new();
        latest.insert("cemu".to_string(), parse_release(CEMU).unwrap());
        latest.insert("xemu".to_string(), Release { tag_name: "v1".into(), assets: vec![] });
        let s = statuses(&root, &latest);
        assert!(!s.iter().any(|e| e.id == "eden"), "no online source and not installed");
        let cemu = s.iter().find(|e| e.id == "cemu").unwrap();
        assert_eq!((cemu.installed.as_deref(), cemu.latest.as_deref(), cemu.has_asset), (Some("v2.5"), Some("v2.6"), true));
        assert!(!s.iter().find(|e| e.id == "xemu").unwrap().has_asset);
        assert!(s.iter().find(|e| e.id == "pcsx2").unwrap().has_asset);
    }

    /// Real network: GitHub API + melonDS download into a temp dir. Run with `-- --ignored`.
    #[test]
    #[ignore]
    fn live_install_melonds() {
        let d = tmp("svc-live");
        let (latest, err) = latest_releases(&d.join("latest.json"), 1, &github_get);
        assert_eq!(err, None, "GitHub check failed");
        let def = crate::emulators::catalog::find("melonds").unwrap();
        let mut last = 0;
        let exe = crate::emulators::install::install(def, &latest["melonds"], &d, &download, &mut |done, _| last = done).unwrap();
        assert!(exe.is_file(), "{exe:?}");
        assert!(last > 1_000_000);
        println!("installed {:?} version {:?}", exe, crate::emulators::install::installed_version(&d, "melonds"));
        println!("statuses: {:?}", statuses(&d, &latest).iter().map(|s| (s.id.clone(), s.has_asset)).collect::<Vec<_>>());
    }

    #[test]
    fn install_rejects_parallel() {
        let locks = InstallLocks::default();
        let g = locks.try_lock("cemu");
        assert!(g.is_some());
        assert!(locks.try_lock("cemu").is_none());
        assert!(locks.try_lock("xemu").is_some());
        drop(g);
        assert!(locks.try_lock("cemu").is_some());
    }
}
