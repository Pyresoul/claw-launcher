use super::archive::{extract, find_exe, flatten_single_root};
use super::catalog::{pick_asset, EmuDef, Release};
use std::path::{Path, PathBuf};

/// (url, progress(done, total)) -> file bytes
pub type Download<'a> = &'a dyn Fn(&str, &mut dyn FnMut(u64, u64)) -> Result<Vec<u8>, String>;

/// Downloads, verifies, unpacks and swaps in a new version. An existing install is only
/// replaced after the new one is fully unpacked and its exe was found; on error it stays untouched.
pub fn install(
    def: &EmuDef,
    release: &Release,
    root: &Path,
    download: Download,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<PathBuf, String> {
    recover(root, def.id);
    let asset = pick_asset(def, release).ok_or("Kein Windows-Download gefunden")?;
    let bytes = download(&asset.browser_download_url, progress)?;
    if let Some(expected) = asset.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")) {
        use sha2::{Digest, Sha256};
        let actual: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
        if !actual.eq_ignore_ascii_case(expected) {
            return Err("Prüfsumme stimmt nicht".into());
        }
    }
    std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let ext = Path::new(&asset.name).extension().and_then(|e| e.to_str()).unwrap_or("zip");
    let archive = root.join(format!("{}.download.{ext}", def.id));
    let staging = root.join(format!("{}.new", def.id));
    let result = stage(def, release, &bytes, &archive, &staging).and_then(|rel_exe| swap_in(root, def.id, &staging).map(|dir| dir.join(rel_exe)));
    let _ = std::fs::remove_file(&archive);
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&staging);
    }
    result
}

/// Writes and unpacks the archive into `staging`; returns the exe path relative to it.
fn stage(def: &EmuDef, release: &Release, bytes: &[u8], archive: &Path, staging: &Path) -> Result<PathBuf, String> {
    let _ = std::fs::remove_dir_all(staging);
    std::fs::write(archive, bytes).map_err(|e| e.to_string())?;
    extract(archive, staging)?;
    flatten_single_root(staging).map_err(|e| e.to_string())?;
    let exe = find_exe(staging, def.exe_prefix).ok_or("Emulator-Programm nicht im Archiv gefunden")?;
    let rel_exe = exe.strip_prefix(staging).map_err(|e| e.to_string())?.to_path_buf();
    // The shipped file list lets the next update tell release files from user data.
    let info = serde_json::json!({ "version": release.tag_name, "exe": rel_exe, "files": shipped_files(staging) });
    std::fs::write(staging.join("installed.json"), info.to_string()).map_err(|e| e.to_string())?;
    Ok(rel_exe)
}

/// `<id>` → `<id>.old`, `<id>.new` → `<id>`, then carry user data over and drop `<id>.old`.
fn swap_in(root: &Path, id: &str, staging: &Path) -> Result<PathBuf, String> {
    let dir = root.join(id);
    let old = root.join(format!("{id}.old"));
    if dir.exists() {
        std::fs::rename(&dir, &old).map_err(|e| format!("Alte Version ist noch in Benutzung: {e}"))?;
    }
    if let Err(e) = std::fs::rename(staging, &dir) {
        let _ = std::fs::rename(&old, &dir);
        return Err(e.to_string());
    }
    finish_merge(&old, &dir);
    Ok(dir)
}

/// Relative paths ("/"-separated) of every file in `dir`.
fn shipped_files(dir: &Path) -> Vec<String> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(base, &p, out);
            } else if let Ok(rel) = p.strip_prefix(base) {
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut out = vec![];
    walk(dir, dir, &mut out);
    out
}

/// Portable emulators keep saves, firmware and config next to the exe (RPCS3 dev_hdd0, PPSSPP memstick).
/// Files of the old folder that the old release did not ship are user data: they move into the new
/// folder unless the new release ships a file of the same name. `<id>.old` is deleted only if every move worked.
fn finish_merge(old: &Path, dir: &Path) {
    if !old.exists() {
        return;
    }
    let old_shipped: std::collections::HashSet<String> = std::fs::read_to_string(old.join("installed.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.get("files")?.as_array().map(|a| a.iter().filter_map(|f| f.as_str().map(str::to_owned)).collect()))
        .unwrap_or_default();
    if merge_leftovers(old, old, dir, &old_shipped).is_ok() {
        let _ = std::fs::remove_dir_all(old);
    }
}

fn merge_leftovers(base: &Path, from: &Path, into: &Path, shipped: &std::collections::HashSet<String>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let path = entry.path();
        let target = into.join(entry.file_name());
        let rel = path.strip_prefix(base).map(|r| r.to_string_lossy().replace('\\', "/")).unwrap_or_default();
        if entry.file_type()?.is_dir() {
            if target.is_dir() {
                merge_leftovers(base, &path, &target, shipped)?;
            } else if !target.exists() && !shipped.iter().any(|f| f.starts_with(&format!("{rel}/"))) {
                std::fs::rename(&path, &target)?;
            } else if !target.exists() {
                std::fs::create_dir_all(&target)?;
                merge_leftovers(base, &path, &target, shipped)?;
            }
        } else if !target.exists() && !shipped.contains(&rel) && rel != "installed.json" {
            std::fs::rename(&path, &target)?;
        }
    }
    Ok(())
}

/// Repairs an interrupted swap: `<id>.old` without `<id>` is restored, leftovers next to `<id>` are merged.
fn recover(root: &Path, id: &str) {
    let dir = root.join(id);
    let old = root.join(format!("{id}.old"));
    if !old.exists() {
        return;
    }
    if !dir.exists() {
        let _ = std::fs::rename(&old, &dir);
    } else {
        finish_merge(&old, &dir);
    }
}

fn installed_info(root: &Path, id: &str) -> Option<serde_json::Value> {
    serde_json::from_str(&std::fs::read_to_string(root.join(id).join("installed.json")).ok()?).ok()
}

pub fn installed_version(root: &Path, id: &str) -> Option<String> {
    installed_info(root, id)?.get("version")?.as_str().map(str::to_owned)
}

/// Exe recorded at install time; scanning the folder (may hold thousands of save files) only as fallback.
pub fn installed_exe(root: &Path, def: &EmuDef) -> Option<PathBuf> {
    let recorded = installed_info(root, def.id)
        .and_then(|i| i.get("exe")?.as_str().map(|rel| root.join(def.id).join(rel)))
        .filter(|p| p.is_file());
    recorded.or_else(|| find_exe(&root.join(def.id), def.exe_prefix))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::emulators::archive::tests::{make_zip, tmp};
    use crate::emulators::catalog::{find, Asset};

    fn release(tag: &str, digest: Option<String>) -> Release {
        Release {
            tag_name: tag.into(),
            assets: vec![Asset {
                name: "cemu-2.6-windows-x64.zip".into(),
                browser_download_url: "https://x/cemu.zip".into(),
                size: 0,
                digest,
            }],
        }
    }

    fn zip_bytes(name: &str, files: &[(&str, &[u8])]) -> Vec<u8> {
        let d = tmp(name);
        make_zip(&d.join("z.zip"), files);
        std::fs::read(d.join("z.zip")).unwrap()
    }

    fn sha256_hex(bytes: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn install_fresh() {
        let root = tmp("inst-fresh");
        let bytes = zip_bytes("z-fresh", &[("Cemu_2.6/Cemu.exe", b"x")]);
        let dl = |_: &str, p: &mut dyn FnMut(u64, u64)| -> Result<Vec<u8>, String> {
            p(1, 1);
            Ok(bytes.clone())
        };
        let mut seen = 0;
        let exe = install(find("cemu").unwrap(), &release("v2.6", Some(format!("sha256:{}", sha256_hex(&bytes)))), &root, &dl, &mut |d, _| seen = d).unwrap();
        assert_eq!(exe, root.join("cemu").join("Cemu.exe"));
        assert_eq!(installed_version(&root, "cemu").as_deref(), Some("v2.6"));
        assert_eq!(installed_exe(&root, find("cemu").unwrap()), Some(exe));
        assert_eq!(seen, 1);
    }

    #[test]
    fn update_replaces_old_and_writes_version() {
        let root = tmp("inst-update");
        let v1 = zip_bytes("z-v1", &[("Cemu.exe", b"1"), ("old.txt", b"o")]);
        let v2 = zip_bytes("z-v2", &[("Cemu.exe", b"2")]);
        install(find("cemu").unwrap(), &release("v1", None), &root, &|_, _| Ok(v1.clone()), &mut |_, _| {}).unwrap();
        install(find("cemu").unwrap(), &release("v2", None), &root, &|_, _| Ok(v2.clone()), &mut |_, _| {}).unwrap();
        assert_eq!(installed_version(&root, "cemu").as_deref(), Some("v2"));
        assert_eq!(std::fs::read(root.join("cemu").join("Cemu.exe")).unwrap(), b"2");
        assert!(!root.join("cemu").join("old.txt").exists());
        assert!(!root.join("cemu.old").exists());
    }

    #[test]
    fn update_keeps_user_data() {
        let root = tmp("inst-userdata");
        let v1 = zip_bytes("z-ud1", &[("Cemu.exe", b"1"), ("config/default.ini", b"d1")]);
        let v2 = zip_bytes("z-ud2", &[("Cemu.exe", b"2"), ("config/default.ini", b"d2")]);
        install(find("cemu").unwrap(), &release("v1", None), &root, &|_, _| Ok(v1.clone()), &mut |_, _| {}).unwrap();
        // Written by the emulator after install: saves and user config.
        std::fs::create_dir_all(root.join("cemu").join("dev_hdd0").join("savedata")).unwrap();
        std::fs::write(root.join("cemu").join("dev_hdd0").join("savedata").join("save.dat"), b"save").unwrap();
        std::fs::write(root.join("cemu").join("config").join("user.ini"), b"u").unwrap();
        install(find("cemu").unwrap(), &release("v2", None), &root, &|_, _| Ok(v2.clone()), &mut |_, _| {}).unwrap();
        let dir = root.join("cemu");
        assert_eq!(std::fs::read(dir.join("dev_hdd0").join("savedata").join("save.dat")).unwrap(), b"save");
        assert_eq!(std::fs::read(dir.join("config").join("user.ini")).unwrap(), b"u");
        assert_eq!(std::fs::read(dir.join("config").join("default.ini")).unwrap(), b"d2");
        assert_eq!(std::fs::read(dir.join("Cemu.exe")).unwrap(), b"2");
        assert!(!root.join("cemu.old").exists());
    }

    #[test]
    fn restores_old_after_interrupted_swap() {
        let root = tmp("inst-restore");
        let v1 = zip_bytes("z-r1", &[("Cemu.exe", b"1")]);
        install(find("cemu").unwrap(), &release("v1", None), &root, &|_, _| Ok(v1.clone()), &mut |_, _| {}).unwrap();
        std::fs::write(root.join("cemu").join("save.dat"), b"save").unwrap();
        // Crash between "<id> -> <id>.old" and "<id>.new -> <id>".
        std::fs::rename(root.join("cemu"), root.join("cemu.old")).unwrap();
        let err = install(find("cemu").unwrap(), &release("v2", None), &root, &|_, _| Err("offline".into()), &mut |_, _| {});
        assert!(err.is_err());
        assert_eq!(std::fs::read(root.join("cemu").join("save.dat")).unwrap(), b"save");
    }

    #[test]
    fn installed_exe_uses_recorded_path() {
        let root = tmp("inst-exepath");
        // A second root entry so the single-root flattening does not lift bin/ away.
        let bytes = zip_bytes("z-exepath", &[("bin/Cemu.exe", b"x"), ("readme.txt", b"r")]);
        install(find("cemu").unwrap(), &release("v1", None), &root, &|_, _| Ok(bytes.clone()), &mut |_, _| {}).unwrap();
        let json = std::fs::read_to_string(root.join("cemu").join("installed.json")).unwrap();
        assert!(json.contains("bin"), "{json}");
        assert_eq!(installed_exe(&root, find("cemu").unwrap()), Some(root.join("cemu").join("bin").join("Cemu.exe")));
    }

    #[test]
    fn digest_mismatch_aborts() {
        let root = tmp("inst-digest");
        let v1 = zip_bytes("z-d1", &[("Cemu.exe", b"1")]);
        install(find("cemu").unwrap(), &release("v1", None), &root, &|_, _| Ok(v1.clone()), &mut |_, _| {}).unwrap();
        let err = install(find("cemu").unwrap(), &release("v2", Some("sha256:00".into())), &root, &|_, _| Ok(v1.clone()), &mut |_, _| {});
        assert_eq!(err, Err("Prüfsumme stimmt nicht".into()));
        assert_eq!(installed_version(&root, "cemu").as_deref(), Some("v1"));
        assert!(!root.join("cemu.new").exists());
    }

    #[test]
    fn failed_install_keeps_old_version() {
        let root = tmp("inst-fail");
        let v1 = zip_bytes("z-f1", &[("Cemu.exe", b"1")]);
        install(find("cemu").unwrap(), &release("v1", None), &root, &|_, _| Ok(v1.clone()), &mut |_, _| {}).unwrap();
        let err = install(find("cemu").unwrap(), &release("v2", None), &root, &|_, _| Err("offline".into()), &mut |_, _| {});
        assert!(err.is_err());
        assert_eq!(installed_version(&root, "cemu").as_deref(), Some("v1"));
    }

    #[test]
    fn missing_exe_aborts() {
        let root = tmp("inst-noexe");
        let bytes = zip_bytes("z-noexe", &[("readme.txt", b"x")]);
        let err = install(find("cemu").unwrap(), &release("v1", None), &root, &|_, _| Ok(bytes.clone()), &mut |_, _| {});
        assert!(err.is_err());
        assert!(!root.join("cemu").exists());
        assert!(!root.join("cemu.new").exists());
    }

    #[test]
    fn no_asset_is_error() {
        let root = tmp("inst-noasset");
        let r = Release { tag_name: "v1".into(), assets: vec![] };
        let err = install(find("cemu").unwrap(), &r, &root, &|_, _| Ok(vec![]), &mut |_, _| {});
        assert_eq!(err, Err("Kein Windows-Download gefunden".into()));
    }
}
