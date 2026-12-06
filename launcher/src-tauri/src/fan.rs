//! Per-game fan level through the EC fan curve (ec.rs). Same lifecycle as fps.rs: the original curve
//! (both tables) is saved once before the first change and restored when the game ends.
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

pub type Curve = [u8; 7];

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    #[default]
    Standard,
    Quiet,
    Cool,
}

/// Original curves of both EC tables (sub 0x01 and 0x02).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Original {
    pub t1: Curve,
    pub t2: Curve,
}

pub type Get<'a> = &'a dyn Fn(u8) -> Result<Curve, String>;
pub type Set<'a> = &'a dyn Fn(u8, Curve) -> Result<(), String>;

/// Callers hold this around begin/end: both use the restore file and the EC.
pub static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Curve for a level, derived from the original (spec phase 7). From 74 °C (points 4–6) never below it.
pub fn curve_for(level: Level, orig: Curve) -> Curve {
    let mut c = orig;
    for (i, v) in c.iter_mut().enumerate().skip(1) {
        *v = match level {
            Level::Standard => *v,
            Level::Quiet if i < 4 => v.saturating_sub(10),
            Level::Quiet => *v,
            Level::Cool => v.saturating_add(15).min(100),
        };
    }
    c
}

/// Only curves the EC can take safely: percent values, never falling with temperature.
pub fn valid(c: &Curve) -> bool {
    c.iter().all(|&v| v <= 100) && c.windows(2).all(|w| w[0] <= w[1])
}

pub fn begin(level: Level, get: Get, set: Set, store: &Path) -> Result<(), String> {
    let existing = pending(store);
    if level == Level::Standard {
        return if existing.is_some() { end(set, store) } else { Ok(()) };
    }
    let orig = match existing {
        Some(o) => o,
        None => {
            let o = Original { t1: get(1)?, t2: get(2)? };
            // The same check as pending(): an original that would be ignored later must not be changed now.
            if !safe(&o.t1) || !safe(&o.t2) {
                return Err("Lüfterkurve des Geräts nicht eindeutig lesbar".into());
            }
            write_atomic(store, &serde_json::to_vec(&o).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
            o
        }
    };
    let result = [(1u8, orig.t1), (2u8, orig.t2)].into_iter().try_for_each(|(t, c)| {
        let new = curve_for(level, c);
        if valid(&new) { set(t, new) } else { Err("berechnete Lüfterkurve ungültig".into()) }
    });
    if result.is_err() {
        let _ = end(set, store);
    }
    result
}

/// Restores both original tables (best effort) and clears the pending file when both worked.
pub fn end(set: Set, store: &Path) -> Result<(), String> {
    let Some(o) = pending(store) else { return Ok(()) };
    let r1 = set(1, o.t1);
    let r2 = set(2, o.t2);
    r1.and(r2)?;
    let _ = std::fs::remove_file(store);
    Ok(())
}

/// The saved original, only if it is a curve the EC may safely get back: a tampered or broken file
/// (e.g. all zeros, fan off under load) is ignored, and the next begin reads the EC's curve fresh.
pub fn pending(store: &Path) -> Option<Original> {
    std::fs::read(store).ok().and_then(|b| serde_json::from_slice::<Original>(&b).ok()).filter(|o| safe(&o.t1) && safe(&o.t2))
}

/// Valid and with real cooling at the hottest point (MSI's own curve has 75 % there).
pub fn safe(c: &Curve) -> bool {
    valid(c) && c[6] >= 50
}

pub fn get(path: &Path, id: &str) -> Level {
    load(path).get(id).copied().unwrap_or_default()
}

pub fn set(path: &Path, id: &str, level: Level) -> std::io::Result<()> {
    let mut all = load(path);
    if level == Level::Standard {
        all.remove(id);
    } else {
        all.insert(id.to_string(), level);
    }
    write_atomic(path, &serde_json::to_vec(&all)?)
}

fn load(path: &Path) -> HashMap<String, Level> {
    std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const MSI: Curve = [0, 40, 49, 58, 67, 75, 75];

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("claw-fan-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn levels_from_the_msi_curve() {
        assert_eq!(curve_for(Level::Standard, MSI), MSI);
        assert_eq!(curve_for(Level::Quiet, MSI), [0, 30, 39, 48, 67, 75, 75]);
        assert_eq!(curve_for(Level::Cool, MSI), [0, 55, 64, 73, 82, 90, 90]);
        assert_eq!(curve_for(Level::Cool, [0, 90, 95, 98, 100, 100, 100]), [0, 100, 100, 100, 100, 100, 100]);
        assert_eq!(curve_for(Level::Quiet, [0, 5, 8, 20, 30, 40, 40])[1], 0);
    }

    #[test]
    fn quiet_never_falls_below_msi_from_74_degrees() {
        let q = curve_for(Level::Quiet, MSI);
        assert!((4..7).all(|i| q[i] >= MSI[i]));
        assert!(valid(&q));
    }

    #[test]
    fn invalid_curves() {
        assert!(valid(&MSI));
        assert!(!valid(&[0, 40, 30, 58, 67, 75, 75]), "falling");
        assert!(!valid(&[0, 40, 49, 58, 67, 75, 120]), "over 100 %");
    }

    #[test]
    fn begin_saves_both_tables_once_and_end_restores() {
        let store = tmp("cycle").join("fan_restore.json");
        let ec = RefCell::new([MSI, MSI]);
        let get = |t: u8| Ok(ec.borrow()[(t - 1) as usize]);
        let set = |t: u8, c: Curve| {
            ec.borrow_mut()[(t - 1) as usize] = c;
            Ok(())
        };
        begin(Level::Cool, &get, &set, &store).unwrap();
        assert_eq!(ec.borrow()[0], curve_for(Level::Cool, MSI));
        assert_eq!(ec.borrow()[1], curve_for(Level::Cool, MSI));
        begin(Level::Quiet, &get, &set, &store).unwrap();
        assert_eq!(ec.borrow()[0], curve_for(Level::Quiet, MSI), "derived from the original, not from Cool");
        assert_eq!(pending(&store), Some(Original { t1: MSI, t2: MSI }));
        end(&set, &store).unwrap();
        assert_eq!(*ec.borrow(), [MSI, MSI]);
        assert_eq!(pending(&store), None);
    }

    #[test]
    fn standard_restores_and_failed_set_rolls_back() {
        let store = tmp("roll").join("fan_restore.json");
        let calls = RefCell::new(0);
        let get = |_| Ok(MSI);
        let ok = |_, _| {
            *calls.borrow_mut() += 1;
            Ok(())
        };
        begin(Level::Standard, &get, &ok, &store).unwrap();
        assert_eq!(*calls.borrow(), 0, "nothing pending, nothing written");
        let fail = |t: u8, c: Curve| if t == 2 && c != MSI { Err("EC lehnt ab".to_string()) } else { Ok(()) };
        assert!(begin(Level::Cool, &get, &fail, &store).is_err());
        assert_eq!(pending(&store), None, "rolled back to the original");
    }

    #[test]
    fn unsafe_original_is_refused() {
        let store = tmp("unsafe").join("fan_restore.json");
        let get = |_| Ok([0, 40, 30, 58, 67, 75, 75]);
        let set = |_, _| Ok(());
        assert!(begin(Level::Cool, &get, &set, &store).is_err());
    }

    #[test]
    fn unsafe_restore_file_is_ignored() {
        let store = tmp("tamper").join("fan_restore.json");
        std::fs::write(&store, r#"{"t1":[0,0,0,0,0,0,0],"t2":[0,0,0,0,0,0,0]}"#).unwrap();
        assert_eq!(pending(&store), None);
        let set = |_: u8, c: Curve| if c == [0; 7] { panic!("all-zero curve sent to the EC") } else { Ok(()) };
        end(&set, &store).unwrap();
        std::fs::write(&store, serde_json::to_vec(&Original { t1: MSI, t2: MSI }).unwrap()).unwrap();
        assert_eq!(pending(&store), Some(Original { t1: MSI, t2: MSI }));
    }

    #[test]
    fn per_game_store() {
        let p = tmp("store").join("fan.json");
        set(&p, "steam:1", Level::Cool).unwrap();
        assert_eq!(get(&p, "steam:1"), Level::Cool);
        set(&p, "steam:1", Level::Standard).unwrap();
        assert_eq!(get(&p, "steam:1"), Level::Standard);
        assert_eq!(load(&p).len(), 0);
    }
}
