//! Per-game refresh rate (system.rs sets the display mode). Same lifecycle as fps.rs: the original rate
//! is saved once before the first change and restored when the game ends. 0 = Standard (no change).
use std::collections::HashMap;
use std::path::Path;

pub type Get<'a> = &'a dyn Fn() -> Result<u32, String>;
pub type Set<'a> = &'a dyn Fn(u32) -> Result<(), String>;

/// Callers hold this around begin/end: both use the restore file and the display mode.
pub static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Applies `hz` (one of `offered`), saving the original rate first (once). 0 restores a pending original.
pub fn begin(hz: u32, offered: &[u32], get: Get, set: Set, store: &Path) -> Result<(), String> {
    let existing = pending(store);
    if hz == 0 {
        return if existing.is_some() { end(set, store) } else { Ok(()) };
    }
    if !offered.contains(&hz) {
        return Err(format!("{hz} Hz bietet das Display nicht an"));
    }
    if existing.is_none() {
        write_atomic(store, get()?.to_string().as_bytes()).map_err(|e| e.to_string())?;
    }
    if let Err(e) = set(hz) {
        let _ = end(set, store);
        return Err(e);
    }
    Ok(())
}

/// Restores the pending original and clears it when that worked.
pub fn end(set: Set, store: &Path) -> Result<(), String> {
    let Some(original) = pending(store) else { return Ok(()) };
    set(original)?;
    let _ = std::fs::remove_file(store);
    Ok(())
}

pub fn pending(store: &Path) -> Option<u32> {
    std::fs::read_to_string(store).ok().and_then(|s| s.trim().parse().ok()).filter(|&hz| hz > 0)
}

/// Saved rate per game id (hz.json); 0 = Standard.
pub fn get(path: &Path, id: &str) -> u32 {
    load(path).get(id).copied().unwrap_or(0)
}

pub fn set(path: &Path, id: &str, hz: u32) -> std::io::Result<()> {
    let mut all = load(path);
    if hz == 0 {
        all.remove(id);
    } else {
        all.insert(id.to_string(), hz);
    }
    write_atomic(path, &serde_json::to_vec(&all)?)
}

fn load(path: &Path) -> HashMap<String, u32> {
    std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("claw-hz-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn begin_saves_original_once_and_end_restores() {
        let store = tmp("cycle").join("hz_restore.txt");
        let now = Cell::new(120);
        let get = || Ok(now.get());
        let set = |hz| {
            now.set(hz);
            Ok(())
        };
        begin(60, &[60, 120], &get, &set, &store).unwrap();
        assert_eq!((now.get(), pending(&store)), (60, Some(120)));
        begin(60, &[60, 120], &get, &set, &store).unwrap();
        assert_eq!(pending(&store), Some(120), "original kept, not the game's rate");
        begin(0, &[60, 120], &get, &set, &store).unwrap();
        assert_eq!((now.get(), pending(&store)), (120, None));
    }

    #[test]
    fn refuses_unoffered_rate_and_rolls_back_failed_set() {
        let store = tmp("fail").join("hz_restore.txt");
        let get = || Ok(120);
        assert!(begin(75, &[60, 120], &get, &|_| Ok(()), &store).is_err());
        assert_eq!(pending(&store), None);
        let fail = |hz| if hz == 60 { Err("abgelehnt".to_string()) } else { Ok(()) };
        assert!(begin(60, &[60, 120], &get, &fail, &store).is_err());
        assert_eq!(pending(&store), None, "original restored after the failed set");
    }

    #[test]
    fn per_game_store() {
        let p = tmp("store").join("hz.json");
        set(&p, "steam:1", 60).unwrap();
        assert_eq!(get(&p, "steam:1"), 60);
        set(&p, "steam:1", 0).unwrap();
        assert_eq!(get(&p, "steam:1"), 0);
    }
}
