use crate::library::Game;
use std::path::{Path, PathBuf};

/// %APPDATA%\ClawLauncher. Elevated tasks use this one: creating a folder in a user's path as admin could be
/// redirected by that user.
pub fn data_path() -> PathBuf {
    dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("ClawLauncher")
}

/// data_path(), created if missing.
pub fn data_dir() -> PathBuf {
    let dir = data_path();
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// <install dir>\helper: written only by the elevated helper tasks, read by the launcher. Inside Program Files
/// it inherits that folder's protection (users read-only), so a process without admin rights cannot plant links
/// there that would turn the tasks' file writes against protected files (review 2026-12-06).
pub fn helper_dir() -> PathBuf {
    let dir = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.join("helper"))).unwrap_or_else(|| PathBuf::from("helper"));
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// Sets (or with None removes) text values in settings.json; the rest stays. A file that cannot be read is not overwritten.
pub fn edit_settings(path: &Path, changes: &[(&str, Option<&str>)]) -> Result<(), String> {
    let mut v: serde_json::Value = match std::fs::read(path) {
        Ok(b) => serde_json::from_slice(&b).map_err(|e| format!("Nicht gespeichert: settings.json: {e}"))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => serde_json::json!({}),
        Err(e) => return Err(format!("Nicht gespeichert: {e}")),
    };
    let map = v.as_object_mut().ok_or("Nicht gespeichert: settings.json")?;
    for (key, value) in changes {
        match value {
            Some(text) => map.insert(key.to_string(), (*text).into()),
            None => map.remove(*key),
        };
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(&v).map_err(|e| e.to_string())?).and_then(|_| std::fs::rename(&tmp, path)).map_err(|e| format!("Nicht gespeichert: {e}"))
}

/// Missing or unreadable cache yields an empty library, never an error.
pub fn load_library(path: &Path) -> Vec<Game> {
    std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Atomic: writes `<path>.tmp`, then renames over `path`.
pub fn save_library(path: &Path, games: &[Game]) -> std::io::Result<()> {
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(games)?)?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{LaunchTarget, Source};

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("claw-store-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn sample() -> Vec<Game> {
        vec![Game {
            id: "steam:1".into(),
            title: "A".into(),
            source: Source::Steam,
            launch: LaunchTarget::Exe { path: "C:\\a.exe".into(), args: vec!["-x".into()] },
            install_dir: Some("C:\\".into()),
            size_bytes: None,
            platform: None,
        }]
    }

    #[test]
    fn save_then_load_roundtrip() {
        let p = tmp("rt").join("library.json");
        save_library(&p, &sample()).unwrap();
        assert_eq!(load_library(&p), sample());
    }

    #[test]
    fn load_old_cache_without_size() {
        let p = tmp("oldcache").join("library.json");
        std::fs::write(&p, r#"[{"id":"steam:1","title":"A","source":"steam","launch":{"kind":"url","url":"x"},"install_dir":null}]"#).unwrap();
        let games = load_library(&p);
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].size_bytes, None);
    }

    #[test]
    fn load_missing_returns_empty() {
        assert!(load_library(&tmp("missing").join("library.json")).is_empty());
    }

    #[test]
    fn load_corrupt_returns_empty() {
        let p = tmp("corrupt").join("library.json");
        std::fs::write(&p, "{\"broken").unwrap();
        assert!(load_library(&p).is_empty());
    }

    #[test]
    fn save_is_atomic() {
        let d = tmp("atomic");
        let p = d.join("library.json");
        save_library(&p, &sample()).unwrap();
        save_library(&p, &sample()).unwrap();
        let leftovers: Vec<_> = std::fs::read_dir(&d)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().is_some_and(|x| x == "tmp"))
            .collect();
        assert!(leftovers.is_empty());
    }
}
