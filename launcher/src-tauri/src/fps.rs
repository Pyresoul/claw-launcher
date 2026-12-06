//! Per-game FPS limit through the Intel driver (igcl.rs). Same lifecycle as power.rs: the driver's
//! original limit is saved once before the first change and restored when the game ends.
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

/// Offered limits; 0 means no limit ("Aus").
pub const STEPS: [u32; 4] = [30, 40, 45, 60];

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Limit {
    pub enable: bool,
    pub value: i32,
}

pub type Get<'a> = &'a dyn Fn() -> Result<Limit, String>;
pub type Set<'a> = &'a dyn Fn(Limit) -> Result<(), String>;

/// Callers hold this around begin/end: both use the restore file and the driver.
pub static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn valid(fps: u32) -> bool {
    fps == 0 || STEPS.contains(&fps)
}

/// Applies `fps` for a game, saving the driver's original limit first (once). 0 restores a pending original.
pub fn begin(fps: u32, get: Get, set: Set, store: &Path) -> Result<(), String> {
    if !valid(fps) {
        return Err(format!("{fps} FPS wird nicht angeboten"));
    }
    let existing = pending(store);
    if fps == 0 {
        return if existing.is_some() { end(set, store) } else { Ok(()) };
    }
    if existing.is_none() {
        save(store, &get()?)?; // on disk before anything changes, so a crash can still be undone
    }
    if let Err(e) = set(Limit { enable: true, value: fps as i32 }) {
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

pub fn pending(store: &Path) -> Option<Limit> {
    std::fs::read(store).ok().and_then(|b| serde_json::from_slice(&b).ok())
}

/// Saved limit per game id (fps.json); 0 = none.
pub fn get(path: &Path, id: &str) -> u32 {
    load(path).get(id).copied().unwrap_or(0)
}

pub fn set(path: &Path, id: &str, fps: u32) -> std::io::Result<()> {
    let mut all = load(path);
    if fps == 0 {
        all.remove(id);
    } else {
        all.insert(id.to_string(), fps);
    }
    write_atomic(path, &serde_json::to_vec(&all)?)
}

fn save(store: &Path, l: &Limit) -> Result<(), String> {
    write_atomic(store, &serde_json::to_vec(l).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

fn load(path: &Path) -> HashMap<String, u32> {
    std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("claw-fps-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    const OFF: Limit = Limit { enable: false, value: 0 };

    #[test]
    fn begin_saves_original_once_and_end_restores() {
        let store = tmp("cycle").join("fps_restore.json");
        let driver = RefCell::new(OFF);
        let get = || Ok(*driver.borrow());
        let set = |l: Limit| {
            *driver.borrow_mut() = l;
            Ok(())
        };
        begin(30, &get, &set, &store).unwrap();
        assert_eq!(*driver.borrow(), Limit { enable: true, value: 30 });
        begin(45, &get, &set, &store).unwrap();
        assert_eq!(pending(&store), Some(OFF), "original stays the first value");
        end(&set, &store).unwrap();
        assert_eq!(*driver.borrow(), OFF);
        assert_eq!(pending(&store), None);
    }

    #[test]
    fn zero_restores_pending_and_otherwise_does_nothing() {
        let store = tmp("zero").join("fps_restore.json");
        let calls = RefCell::new(0);
        let get = || Ok(Limit { enable: true, value: 90 });
        let set = |_| {
            *calls.borrow_mut() += 1;
            Ok(())
        };
        begin(0, &get, &set, &store).unwrap();
        assert_eq!(*calls.borrow(), 0);
        begin(60, &get, &set, &store).unwrap();
        begin(0, &get, &set, &store).unwrap();
        assert_eq!(pending(&store), None);
        assert_eq!(*calls.borrow(), 2);
    }

    #[test]
    fn failed_set_rolls_back_and_keeps_error() {
        let store = tmp("fail").join("fps_restore.json");
        let get = || Ok(OFF);
        let set = |l: Limit| if l.enable { Err("Treiber lehnt ab".to_string()) } else { Ok(()) };
        assert_eq!(begin(30, &get, &set, &store), Err("Treiber lehnt ab".into()));
        assert_eq!(pending(&store), None);
    }

    #[test]
    fn invalid_values_are_refused() {
        let store = tmp("invalid").join("fps_restore.json");
        let get = || Ok(OFF);
        let set = |_| Ok(());
        assert!(begin(33, &get, &set, &store).is_err());
        assert!(valid(0) && valid(60) && !valid(120));
    }

    #[test]
    fn per_game_store() {
        let p = tmp("store").join("fps.json");
        assert_eq!(get(&p, "steam:1"), 0);
        set(&p, "steam:1", 40).unwrap();
        set(&p, "steam:2", 30).unwrap();
        set(&p, "steam:1", 0).unwrap();
        assert_eq!(get(&p, "steam:1"), 0);
        assert_eq!(get(&p, "steam:2"), 30);
        assert_eq!(load(&p).len(), 1);
    }
}
