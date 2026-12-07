use crate::library::{Game, Source};
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Art {
    pub cover: Option<PathBuf>,
    pub hero: Option<PathBuf>,
    pub logo: Option<PathBuf>,
}

impl Art {
    /// Takes the other's parts where this one has none.
    pub fn fill(&mut self, other: Art) {
        self.cover = self.cover.take().or(other.cover);
        self.hero = self.hero.take().or(other.hero);
        self.logo = self.logo.take().or(other.logo);
    }

    pub fn complete(&self) -> bool {
        self.cover.is_some() && self.hero.is_some() && self.logo.is_some()
    }
}

pub const FILES: [&str; 3] = ["library_600x900.jpg", "library_hero.jpg", "logo.png"];

/// `<librarycache>\<appid>\<file>` or one folder deeper (newer Steam uses hashed subfolders).
pub fn find_in_steam_cache(librarycache: &Path, appid: &str, file: &str) -> Option<PathBuf> {
    // Newer Steam clients name the cover library_capsule.jpg.
    let names: &[&str] = if file == "library_600x900.jpg" { &[file, "library_capsule.jpg"] } else { &[file] };
    let dir = librarycache.join(appid);
    let subdirs: Vec<PathBuf> = std::fs::read_dir(&dir).map(|r| r.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()).unwrap_or_default();
    names.iter().find_map(|n| std::iter::once(&dir).chain(subdirs.iter()).map(|d| d.join(n)).find(|p| p.is_file()))
}

pub fn cdn_url(appid: &str, file: &str) -> String {
    format!("https://shared.steamstatic.com/store_item_assets/steam/apps/{appid}/{file}")
}

/// Steam store API listing an app's current (hashed) image paths; newer apps have no unhashed CDN files.
pub fn store_api_url(appid: &str) -> String {
    let json = format!(r#"{{"ids":[{{"appid":{appid}}}],"context":{{"language":"english","country_code":"US"}},"data_request":{{"include_assets":true}}}}"#);
    format!("https://api.steampowered.com/IStoreBrowseService/GetItems/v1?input_json={}", encode(&json))
}

/// Store API asset name for one of FILES; the store lists no logos.
fn store_key(file: &str) -> Option<&'static str> {
    match file {
        "library_600x900.jpg" => Some("library_capsule"),
        "library_hero.jpg" => Some("library_hero"),
        _ => None,
    }
}

/// Image URL for one of FILES from a store API answer; None if the store has no such asset (logos never).
pub fn store_asset_url(json: &[u8], file: &str) -> Option<String> {
    asset_url(json, store_key(file)?)
}

fn asset_url(json: &[u8], key: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_slice(json).ok()?;
    let assets = &v["response"]["store_items"][0]["assets"];
    let name = assets[key].as_str()?;
    let path = assets["asset_url_format"].as_str()?.replace("${FILENAME}", name);
    Some(format!("https://shared.steamstatic.com/store_item_assets/{path}"))
}

/// Cover or hero in double resolution. The store API knows the current image; the unhashed CDN files can be years
/// old (Cult of PiN still has its former name there). `store` fetches the API answer of the app.
fn steam_large(own: &Path, appid: &str, kind: &str, store: &dyn Fn() -> Result<Option<Vec<u8>>, ()>, fetch: Fetch) -> Option<PathBuf> {
    cached(&own.join(appid), &format!("{kind}_2x.jpg"), || {
        let Some(json) = store()? else { return Ok(None) };
        for key in [format!("library_{kind}_2x"), format!("library_{kind}")] {
            if let Some(url) = asset_url(&json, &key) {
                if let Some(bytes) = fetch(&url)? {
                    return Ok(Some(bytes));
                }
            }
        }
        Ok(None)
    })
}

/// Unhashed CDN path first, then the hashed path from the store API.
fn download(appid: &str, file: &str, fetch: &dyn Fn(&str) -> Result<Option<Vec<u8>>, ()>) -> Result<Option<Vec<u8>>, ()> {
    match fetch(&cdn_url(appid, file))? {
        Some(bytes) => Ok(Some(bytes)),
        None if store_key(file).is_none() => Ok(None),
        None => match fetch(&store_api_url(appid))? {
            Some(json) => match store_asset_url(&json, file) {
                Some(url) => fetch(&url),
                None => Ok(None),
            },
            None => Ok(None),
        },
    }
}

pub(crate) fn same_title(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Percent-encodes everything but ASCII letters and digits.
pub(crate) fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Steam app whose name equals `title` (ignoring case, spaces and symbols like the trademark sign) in a store search answer.
pub fn pick_appid(json: &[u8], title: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_slice(json).ok()?;
    let want = same_title(title);
    v["items"].as_array()?.iter().find(|i| i["name"].as_str().is_some_and(|n| same_title(n) == want)).and_then(|i| i["id"].as_u64()).map(|id| id.to_string())
}

/// Steam app of the same name standing in for a non-Steam game's art. Cached in `<own>	wins<id>.txt`
/// (empty = not on Steam); network errors are not cached.
pub fn steam_twin(own: &Path, game_id: &str, title: &str, fetch: &dyn Fn(&str) -> Result<Option<Vec<u8>>, ()>) -> Option<String> {
    let file = own.join("twins").join(format!("{}.txt", cache_key(game_id)));
    if let Some(cached) = std::fs::read_to_string(&file).ok().filter(|c| !c.is_empty() || fresh_miss(&file)) {
        return (!cached.is_empty()).then_some(cached);
    }
    let url = format!("https://store.steampowered.com/api/storesearch/?term={}&l=english&cc=US", encode(title));
    let found = match fetch(&url) {
        Ok(Some(json)) => pick_appid(&json, title),
        Ok(None) => None,
        Err(()) => return None,
    };
    let _ = std::fs::create_dir_all(file.parent()?).and_then(|_| std::fs::write(&file, found.as_deref().unwrap_or("")));
    found
}

/// A recorded miss (marker or empty cache file) counts this long; then the sources are asked again,
/// since stores and SteamGridDB add art for new games over time.
pub const MISS_TTL: std::time::Duration = std::time::Duration::from_secs(7 * 24 * 3600);

fn fresh_miss(p: &Path) -> bool {
    std::fs::metadata(p).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().map_or(true, |age| age < MISS_TTL))
}

/// HTTP GET with an 8 s timeout: Ok(Some) = 200, Ok(None) = 404, Err = anything else.
pub fn http_get(url: &str) -> Result<Option<Vec<u8>>, ()> {
    let agent: ureq::Agent =
        ureq::Agent::config_builder().timeout_global(Some(std::time::Duration::from_secs(8))).build().into();
    match agent.get(url).call() {
        Ok(mut resp) => resp.body_mut().with_config().limit(32 << 20).read_to_vec().map(Some).map_err(|_| ()),
        Err(ureq::Error::StatusCode(404)) => Ok(None),
        Err(_) => Err(()),
    }
}

/// Own cache, then known-missing marker, then Steam cache, then download.
/// fetch: Ok(Some(bytes)) = 200, Ok(None) = 404 (final), Err(()) = network error (retry later).
pub fn resolve(
    own: &Path,
    steam_cache: Option<&Path>,
    appid: &str,
    file: &str,
    fetch: &dyn Fn(&str) -> Result<Option<Vec<u8>>, ()>,
) -> Option<PathBuf> {
    let dir = own.join(appid);
    let path = dir.join(file);
    if path.is_file() {
        return Some(path);
    }
    let missing = dir.join(format!("{file}.missing"));
    if fresh_miss(&missing) {
        return None;
    }
    if let Some(found) = steam_cache.and_then(|c| find_in_steam_cache(c, appid, file)) {
        return Some(found);
    }
    match download(appid, file, fetch) {
        Ok(Some(bytes)) => {
            std::fs::create_dir_all(&dir).ok()?;
            let tmp = dir.join(format!("{file}.tmp"));
            std::fs::write(&tmp, bytes).ok()?;
            std::fs::rename(&tmp, &path).ok()?;
            Some(path)
        }
        Ok(None) => {
            let _ = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&missing, b""));
            None
        }
        Err(()) => None,
    }
}

/// Folder/file name for a game id: readable prefix plus FNV-1a hash, so non-ASCII ids stay distinct
/// and long ROM names stay below path limits.
pub(crate) fn cache_key(id: &str) -> String {
    let prefix: String = id.chars().take(48).map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let hash = id.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    format!("{prefix}-{hash:016x}")
}

type Fetch<'a> = &'a dyn Fn(&str) -> Result<Option<Vec<u8>>, ()>;

/// Art for a game, filled source by source (phase 6 spec): Steam (cache, CDN, store API) or libretro for
/// ROMs, then the same-named Steam app for everything but Steam games, then SteamGridDB if the user set a key.
pub fn art_for(game: &Game) -> Art {
    let root = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from(".")).join("ClawLauncher").join("art");
    let own = root.join("steam");
    let steam_cache = crate::library::steam::steam_root().map(|r| r.join("appcache").join("librarycache"));
    let steam_art = |appid: &str| {
        let get = |file| resolve(&own, steam_cache.as_deref(), appid, file, &http_get);
        // One API answer serves cover and hero.
        let answer = std::cell::OnceCell::new();
        let store = || answer.get_or_init(|| http_get(&store_api_url(appid))).clone();
        let large = |kind| steam_large(&own, appid, kind, &store, &http_get);
        Art { cover: large("capsule").or_else(|| get(FILES[0])), hero: large("hero").or_else(|| get(FILES[1])), logo: get(FILES[2]) }
    };
    let mut art = match game.source {
        Source::Steam => steam_art(game.id.trim_start_matches("steam:")),
        Source::Emulator => rom_art(&root, game, &http_get),
        _ => Art::default(),
    };
    // Spec: the Steam twin only stands in when the primary source has no cover (ROMs never have logos).
    if game.source != Source::Steam && art.cover.is_none() {
        if let Some(twin) = steam_twin(&own, &game.id, &game.title, &http_get) {
            art.fill(steam_art(&twin));
        }
    }
    if !art.complete() {
        let settings = crate::store::data_dir().join("settings.json");
        if let Some(key) = crate::sgdb::key(&settings) {
            let fetch = |url: &str| http_get_auth(url, Some(&key));
            let extra = sgdb_art(&root, &game.id, &game.title, &art, &fetch);
            art.fill(extra);
        }
    }
    // Picked by the user (covers.rs): wins over every source.
    if let Some(custom) = crate::covers::custom(&game.id) {
        art.cover = Some(custom);
    }
    art
}

/// `<dir>\<file>` from the cache; otherwise downloaded once. 404 leaves a `.missing` marker, network errors none.
fn cached(dir: &Path, file: &str, fetch: impl FnOnce() -> Result<Option<Vec<u8>>, ()>) -> Option<PathBuf> {
    let path = dir.join(file);
    if path.is_file() {
        return Some(path);
    }
    let missing = dir.join(format!("{file}.missing"));
    if fresh_miss(&missing) {
        return None;
    }
    match fetch() {
        Ok(Some(bytes)) => {
            std::fs::create_dir_all(dir).ok()?;
            let tmp = dir.join(format!("{file}.tmp"));
            std::fs::write(&tmp, bytes).ok()?;
            std::fs::rename(&tmp, &path).ok()?;
            Some(path)
        }
        Ok(None) => {
            let _ = std::fs::create_dir_all(dir).and_then(|_| std::fs::write(&missing, b""));
            None
        }
        Err(()) => None,
    }
}

/// libretro-thumbnails box art (cover) and screenshot (hero) for a ROM game.
fn rom_art(root: &Path, game: &Game, fetch: Fetch) -> Art {
    let crate::library::LaunchTarget::Emulator { rom, .. } = &game.launch else { return Art::default() };
    let system = game.id.split(':').nth(1).unwrap_or_default();
    let Some(repo) = crate::retroart::libretro_repo(system, rom) else { return Art::default() };
    let name = crate::retroart::thumb_name(rom);
    let dir = root.join("rom").join(system).join(&name);
    let get = |file, kind| cached(&dir, file, || fetch(&crate::retroart::thumb_url(repo, kind, &name)));
    Art { cover: get("boxart.png", "Named_Boxarts"), hero: get("snap.png", "Named_Snaps"), logo: None }
}

/// SteamGridDB art for the parts `have` lacks. The search result and every miss are cached per game.
fn sgdb_art(root: &Path, game_id: &str, title: &str, have: &Art, fetch: Fetch) -> Art {
    let dir = root.join("sgdb").join(cache_key(game_id));
    let id_file = dir.join("game.txt");
    let id = match std::fs::read_to_string(&id_file).ok().filter(|s| !s.trim().is_empty() || fresh_miss(&id_file)) {
        Some(s) => s.trim().parse::<u64>().ok(),
        None => {
            // Only a valid answer is cached; errors and non-JSON are retried later.
            let found = match fetch(&crate::sgdb::search_url(title)) {
                Ok(Some(json)) => match crate::sgdb::pick_id(&json, title) {
                    crate::sgdb::Lookup::Found(id) => Some(id),
                    crate::sgdb::Lookup::NotFound => None,
                    crate::sgdb::Lookup::Unknown => return Art::default(),
                },
                _ => return Art::default(),
            };
            let _ = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&id_file, found.map(|i| i.to_string()).unwrap_or_default()));
            found
        }
    };
    let Some(id) = id else { return Art::default() };
    let get = |kind: &str| -> Option<PathBuf> {
        // The image type comes from its URL, so look for any cached extension first.
        if let Some(p) = ["png", "jpg", "webp"].iter().map(|e| dir.join(format!("{kind}.{e}"))).find(|p| p.is_file()) {
            return Some(p);
        }
        let missing = dir.join(format!("{kind}.missing"));
        if fresh_miss(&missing) {
            return None;
        }
        let url = match fetch(&crate::sgdb::asset_url(kind, id)) {
            Ok(Some(json)) => crate::sgdb::first_url(&json),
            Ok(None) => None,
            Err(()) => return None,
        };
        let Some(url) = url else {
            let _ = std::fs::write(&missing, b"");
            return None;
        };
        let ext = url.rsplit('.').next().filter(|e| ["png", "jpg", "jpeg", "webp"].contains(e)).unwrap_or("png");
        let file = format!("{kind}.{}", if ext == "jpeg" { "jpg" } else { ext });
        let got = cached(&dir, &file, || fetch(&url));
        if dir.join(format!("{file}.missing")).exists() {
            let _ = std::fs::write(&missing, b""); // the early check above only knows "<kind>.missing"
        }
        got
    };
    Art {
        cover: if have.cover.is_none() { get("cover") } else { None },
        hero: if have.hero.is_none() { get("hero") } else { None },
        logo: if have.logo.is_none() { get("logo") } else { None },
    }
}

/// http_get with an optional Bearer key (SteamGridDB); image downloads from its CDN ignore the header.
pub fn http_get_auth(url: &str, key: Option<&str>) -> Result<Option<Vec<u8>>, ()> {
    let agent: ureq::Agent =
        ureq::Agent::config_builder().timeout_global(Some(std::time::Duration::from_secs(8))).build().into();
    let mut req = agent.get(url);
    if let Some(k) = key.filter(|_| url.starts_with("https://www.steamgriddb.com/api/")) {
        req = req.header("Authorization", &format!("Bearer {k}"));
    }
    match req.call() {
        Ok(mut resp) => resp.body_mut().with_config().limit(32 << 20).read_to_vec().map(Some).map_err(|_| ()),
        Err(ureq::Error::StatusCode(404)) => Ok(None),
        Err(_) => Err(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn large_cover_comes_from_the_store_answer() {
        let own = tmp("large");
        let json = br#"{"response":{"store_items":[{"assets":{"asset_url_format":"steam/apps/7/${FILENAME}?t=1","library_capsule":"h/c.jpg","library_capsule_2x":"h/c_2x.jpg","library_hero":"h/h.jpg"}}]}}"#;
        let fetch = |url: &str| Ok(Some(url.as_bytes().to_vec()));
        let store = || Ok(Some(json.to_vec()));
        let read = |p: Option<PathBuf>| std::fs::read_to_string(p.unwrap()).unwrap();
        assert!(read(steam_large(&own, "7", "capsule", &store, &fetch)).ends_with("/steam/apps/7/h/c_2x.jpg?t=1"));
        assert!(read(steam_large(&own, "7", "hero", &store, &fetch)).ends_with("/h/h.jpg?t=1"), "no 2x: plain one");
        assert!(steam_large(&own, "7", "capsule", &|| panic!("cached"), &fetch).is_some());
        assert_eq!(steam_large(&own, "8", "hero", &|| Err(()), &fetch), None);
        assert!(!own.join("8").exists(), "offline leaves no marker");
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("claw-art-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn steam_cache_flat_and_hashed() {
        let c = tmp("cache");
        std::fs::create_dir_all(c.join("10")).unwrap();
        std::fs::write(c.join("10").join("logo.png"), b"x").unwrap();
        std::fs::create_dir_all(c.join("20").join("abc123")).unwrap();
        std::fs::write(c.join("20").join("abc123").join("logo.png"), b"x").unwrap();
        assert_eq!(find_in_steam_cache(&c, "10", "logo.png"), Some(c.join("10").join("logo.png")));
        assert_eq!(find_in_steam_cache(&c, "20", "logo.png"), Some(c.join("20").join("abc123").join("logo.png")));
        assert_eq!(find_in_steam_cache(&c, "30", "logo.png"), None);
    }

    #[test]
    fn steam_cache_new_cover_name() {
        let c = tmp("capsule");
        std::fs::create_dir_all(c.join("5200620").join("2007")).unwrap();
        std::fs::write(c.join("5200620").join("2007").join("library_capsule.jpg"), b"x").unwrap();
        assert_eq!(find_in_steam_cache(&c, "5200620", "library_600x900.jpg"), Some(c.join("5200620").join("2007").join("library_capsule.jpg")));
    }

    #[test]
    fn cdn_url_format() {
        assert_eq!(cdn_url("219740", "logo.png"), "https://shared.steamstatic.com/store_item_assets/steam/apps/219740/logo.png");
    }

    #[test]
    fn download_is_cached() {
        let own = tmp("dl");
        let calls = Cell::new(0);
        let fetch = |_: &str| -> Result<Option<Vec<u8>>, ()> {
            calls.set(calls.get() + 1);
            Ok(Some(b"img".to_vec()))
        };
        let p = resolve(&own, None, "1", "logo.png", &fetch).unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"img");
        assert_eq!(resolve(&own, None, "1", "logo.png", &fetch), Some(p));
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn negative_cache_skips_download() {
        let own = tmp("neg");
        let calls = Cell::new(0);
        let fetch = |_: &str| -> Result<Option<Vec<u8>>, ()> {
            calls.set(calls.get() + 1);
            Ok(None)
        };
        assert_eq!(resolve(&own, None, "1", "logo.png", &fetch), None);
        assert!(own.join("1").join("logo.png.missing").exists());
        assert_eq!(resolve(&own, None, "1", "logo.png", &fetch), None);
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn network_error_is_retried() {
        let own = tmp("neterr");
        let calls = Cell::new(0);
        let fetch = |_: &str| -> Result<Option<Vec<u8>>, ()> {
            calls.set(calls.get() + 1);
            Err(())
        };
        assert_eq!(resolve(&own, None, "1", "logo.png", &fetch), None);
        assert!(!own.join("1").join("logo.png.missing").exists());
        assert_eq!(resolve(&own, None, "1", "logo.png", &fetch), None);
        assert_eq!(calls.get(), 2);
    }

    const STORE_JSON: &str = r#"{"response":{"store_items":[{"appid":2934220,"assets":{"asset_url_format":"steam/apps/2934220/${FILENAME}?t=1788869989","library_capsule":"c9ba/library_capsule.jpg","library_hero":"cf88/library_hero.jpg"}}]}}"#;

    #[test]
    fn store_asset_url_from_store_api() {
        let base = "https://shared.steamstatic.com/store_item_assets/steam/apps/2934220";
        assert_eq!(store_asset_url(STORE_JSON.as_bytes(), "library_600x900.jpg"), Some(format!("{base}/c9ba/library_capsule.jpg?t=1788869989")));
        assert_eq!(store_asset_url(STORE_JSON.as_bytes(), "library_hero.jpg"), Some(format!("{base}/cf88/library_hero.jpg?t=1788869989")));
        assert_eq!(store_asset_url(STORE_JSON.as_bytes(), "logo.png"), None);
        assert_eq!(store_asset_url(b"{}", "library_hero.jpg"), None);
    }

    #[test]
    fn store_api_url_encodes_query() {
        let u = store_api_url("2934220");
        assert!(u.starts_with("https://api.steampowered.com/IStoreBrowseService/GetItems/v1?input_json=%7B"));
        assert!(u.contains("2934220") && !u.contains('{') && !u.contains('"'));
    }

    #[test]
    fn newer_apps_fall_back_to_hashed_store_assets() {
        let own = tmp("hashed");
        let fetch = |url: &str| -> Result<Option<Vec<u8>>, ()> {
            if url.contains("IStoreBrowseService") {
                Ok(Some(STORE_JSON.as_bytes().to_vec()))
            } else if url.contains("/c9ba/") {
                Ok(Some(b"cover".to_vec()))
            } else {
                Ok(None)
            }
        };
        let p = resolve(&own, None, "2934220", "library_600x900.jpg", &fetch).unwrap();
        assert_eq!(std::fs::read(p).unwrap(), b"cover");
        assert_eq!(resolve(&own, None, "2934220", "logo.png", &fetch), None);
        assert!(own.join("2934220").join("logo.png.missing").exists());
    }

    const SEARCH_JSON: &str = r#"{"total":2,"items":[{"type":"app","name":"The Crew Motorfest | Year 3 Pass","id":3917380},{"type":"app","name":"The Crew\u2122 Motorfest","id":2698940}]}"#;

    #[test]
    fn pick_appid_needs_the_same_title() {
        assert_eq!(pick_appid(SEARCH_JSON.as_bytes(), "The Crew Motorfest"), Some("2698940".into()));
        assert_eq!(pick_appid(SEARCH_JSON.as_bytes(), "The Crew"), None);
        assert_eq!(pick_appid(b"{}", "The Crew Motorfest"), None);
    }

    #[test]
    fn steam_twin_is_cached_including_misses() {
        let own = tmp("twin");
        let calls = Cell::new(0);
        let fetch = |_: &str| -> Result<Option<Vec<u8>>, ()> {
            calls.set(calls.get() + 1);
            Ok(Some(SEARCH_JSON.as_bytes().to_vec()))
        };
        assert_eq!(steam_twin(&own, "ubisoft:8006", "The Crew Motorfest", &fetch), Some("2698940".into()));
        assert_eq!(steam_twin(&own, "ubisoft:8006", "The Crew Motorfest", &fetch), Some("2698940".into()));
        assert_eq!(steam_twin(&own, "ubisoft:1", "Unknown Game", &fetch), None);
        assert_eq!(steam_twin(&own, "ubisoft:1", "Unknown Game", &fetch), None);
        assert_eq!(calls.get(), 2);
    }

    #[test]
    fn old_miss_markers_are_retried() {
        let dir = tmp("expire");
        std::fs::create_dir_all(&dir).unwrap();
        let marker = dir.join("cover.png.missing");
        std::fs::write(&marker, b"").unwrap();
        let fetched = std::cell::Cell::new(0);
        let fetch = || {
            fetched.set(fetched.get() + 1);
            Ok(Some(b"img".to_vec()))
        };
        assert_eq!(cached(&dir, "cover.png", fetch), None, "fresh marker: no new attempt");
        assert_eq!(fetched.get(), 0);
        let old = std::time::SystemTime::now() - MISS_TTL - std::time::Duration::from_secs(60);
        std::fs::File::options().write(true).open(&marker).unwrap().set_modified(old).unwrap();
        assert_eq!(cached(&dir, "cover.png", fetch), Some(dir.join("cover.png")));
        assert_eq!(fetched.get(), 1);
    }

    #[test]
    fn art_missing_everywhere_is_none() {
        let own = tmp("none");
        let cache = tmp("emptycache");
        let fetch = |_: &str| -> Result<Option<Vec<u8>>, ()> { Ok(None) };
        assert_eq!(resolve(&own, Some(&cache), "3900710", "library_600x900.jpg", &fetch), None);
    }
}

#[cfg(test)]
mod source_tests {
    use super::*;
    use crate::library::LaunchTarget;
    use std::cell::RefCell;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("claw-src-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn rom_game(system: &str, rom: &str) -> Game {
        Game {
            id: format!("emulator:{system}:{}", rom.to_lowercase()),
            title: "Crash Bandicoot".into(),
            source: Source::Emulator,
            launch: LaunchTarget::Emulator { emu: "duckstation".into(), rom: PathBuf::from(rom), args: vec![] },
            install_dir: None,
            size_bytes: None,
            platform: Some("PlayStation".into()),
        }
    }

    #[test]
    fn cache_keys_are_short_and_distinct() {
        let a = cache_key("emulator:switch:ゼルダ.nsp");
        let b = cache_key("emulator:switch:マリオ.nsp");
        assert_ne!(a, b);
        assert!(cache_key(&"x".repeat(400)).len() < 100);
        assert!(a.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'));
    }

    #[test]
    fn fill_keeps_present_parts() {
        let mut a = Art { cover: Some("c".into()), hero: None, logo: None };
        a.fill(Art { cover: Some("x".into()), hero: Some("h".into()), logo: None });
        assert_eq!(a, Art { cover: Some("c".into()), hero: Some("h".into()), logo: None });
        assert!(!a.complete());
    }

    #[test]
    fn rom_art_from_libretro_boxart_and_snap() {
        let root = tmp("rom");
        let urls = RefCell::new(vec![]);
        let fetch = |u: &str| -> Result<Option<Vec<u8>>, ()> {
            urls.borrow_mut().push(u.to_string());
            Ok(if u.contains("Named_Boxarts") { Some(b"box".to_vec()) } else { None })
        };
        let a = rom_art(&root, &rom_game("psx", r"C:\ROMs\psx\Crash Bandicoot (USA).chd"), &fetch);
        assert_eq!(std::fs::read(a.cover.unwrap()).unwrap(), b"box");
        assert_eq!(a.hero, None);
        assert!(urls.borrow()[0].ends_with("/Sony_-_PlayStation/master/Named_Boxarts/Crash%20Bandicoot%20%28USA%29.png"));
        // second call is served from cache and the missing snap marker
        let again = rom_art(&root, &rom_game("psx", r"C:\ROMs\psx\Crash Bandicoot (USA).chd"), &fetch);
        assert!(again.cover.is_some());
        assert_eq!(urls.borrow().len(), 2);
    }

    #[test]
    fn switch_roms_have_no_libretro_source() {
        let root = tmp("switch");
        let fetch = |_: &str| -> Result<Option<Vec<u8>>, ()> { panic!("no request expected") };
        assert_eq!(rom_art(&root, &rom_game("switch", r"C:\ROMs\switch\Game.nsp"), &fetch), Art::default());
    }

    #[test]
    fn sgdb_art_searches_once_and_keeps_extension() {
        let root = tmp("sgdb");
        let calls = RefCell::new(0);
        let fetch = |u: &str| -> Result<Option<Vec<u8>>, ()> {
            *calls.borrow_mut() += 1;
            Ok(Some(if u.contains("/search/") {
                br#"{"success":true,"data":[{"id":7,"name":"Game"}]}"#.to_vec()
            } else if u.contains("/grids/game/7") {
                br#"{"data":[{"url":"https://cdn2.steamgriddb.com/grid/x.webp"}]}"#.to_vec()
            } else if u.contains("steamgriddb.com/grid/") {
                b"img".to_vec()
            } else {
                br#"{"data":[]}"#.to_vec()
            }))
        };
        let need = Art { cover: None, hero: None, logo: Some("have".into()) };
        let a = sgdb_art(&root, "ubisoft:1", "Game", &need, &fetch);
        assert!(a.cover.as_ref().unwrap().to_string_lossy().ends_with("cover.webp"));
        assert_eq!((a.hero, a.logo), (None, None));
        let n = *calls.borrow();
        let b = sgdb_art(&root, "ubisoft:1", "Game", &need, &fetch);
        assert!(b.cover.is_some());
        assert_eq!(*calls.borrow(), n, "everything cached, including the missing hero");
    }
}
