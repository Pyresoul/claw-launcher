//! Auto-TDP: per game on/off (autotdp.json). While on, the launcher sets the watt limit itself so the game
//! just reaches its target FPS (the game's FPS limit, else DEFAULT_TARGET): more watts when it falls short,
//! one watt less after a calm stretch at the target. Power is applied as Profile::Manual through power.rs.
use crate::msi::{PL1_MAX, PL1_MIN};
use std::collections::HashMap;
use std::path::Path;

pub const DEFAULT_TARGET: u32 = 60;
/// Samples (one per 2 s) at the target before a watt is taken away.
const CALM: u32 = 3;

/// Next watt limit and calm counter from one FPS sample.
pub fn next_watts(w: u32, fps: f32, target: u32, calm: u32) -> (u32, u32) {
    let t = target as f32;
    let short = (t * 0.05).max(2.0);
    if fps < t - short {
        ((w + 2).min(PL1_MAX), 0)
    } else if fps >= t - 1.0 {
        if calm + 1 >= CALM { (w.saturating_sub(1).max(PL1_MIN), 0) } else { (w, calm + 1) }
    } else {
        (w, 0)
    }
}

pub fn target(fps_limit: u32) -> u32 {
    if fps_limit > 0 { fps_limit } else { DEFAULT_TARGET }
}

pub fn get(path: &Path, id: &str) -> bool {
    load(path).get(id).copied().unwrap_or(false)
}

pub fn set(path: &Path, id: &str, on: bool) -> std::io::Result<()> {
    let mut all = load(path);
    if on {
        all.insert(id.to_string(), true);
    } else {
        all.remove(id);
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(&all)?)?;
    std::fs::rename(&tmp, path)
}

fn load(path: &Path) -> HashMap<String, bool> {
    std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn more_watts_when_short_less_after_calm() {
        assert_eq!(next_watts(15, 50.0, 60, 2), (17, 0), "short of 60: +2 W, calm reset");
        assert_eq!(next_watts(29, 40.0, 60, 0), (30, 0), "capped at the maximum");
        assert_eq!(next_watts(15, 59.5, 60, 0), (15, 1));
        assert_eq!(next_watts(15, 60.0, 60, 2), (14, 0), "third calm sample: -1 W");
        assert_eq!(next_watts(8, 60.0, 60, 2), (8, 0), "never below the minimum");
        assert_eq!(next_watts(15, 57.5, 60, 2), (15, 0), "between: hold, calm reset");
    }

    #[test]
    fn target_from_fps_limit() {
        assert_eq!((target(0), target(40)), (60, 40));
    }

    #[test]
    fn per_game_flag() {
        let d = std::env::temp_dir().join(format!("claw-atdp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("autotdp.json");
        set(&p, "steam:1", true).unwrap();
        assert!(get(&p, "steam:1"));
        set(&p, "steam:1", false).unwrap();
        assert!(!get(&p, "steam:1"));
    }
}
