//! Per-game performance profile, stored in %APPDATA%\ClawLauncher\profiles.json.
use crate::msi::Profile;
use std::collections::HashMap;
use std::path::Path;

/// Missing or corrupt file means no profiles.
pub fn load(path: &Path) -> HashMap<String, Profile> {
    std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn get(path: &Path, game_id: &str) -> Profile {
    load(path).get(game_id).copied().unwrap_or_default()
}

/// Profile::Default removes the entry. Atomic write.
pub fn set(path: &Path, game_id: &str, profile: Profile) -> std::io::Result<()> {
    let mut all = load(path);
    if profile == Profile::Default {
        all.remove(game_id);
    } else {
        all.insert(game_id.to_string(), profile);
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(&all)?)?;
    std::fs::rename(&tmp, path)
}

/// Profile for the current power source: on AC the game's own AC entry ("<id>@ac"), else its battery entry.
pub fn get_for(path: &Path, game_id: &str, on_ac: bool) -> Profile {
    let all = load(path);
    let battery = all.get(game_id).copied().unwrap_or_default();
    if on_ac { all.get(&format!("{game_id}@ac")).copied().unwrap_or(battery) } else { battery }
}

/// Saves for one power source. An AC Standard is stored explicitly, so it does not fall back to the battery profile.
pub fn set_for(path: &Path, game_id: &str, on_ac: bool, profile: Profile) -> std::io::Result<()> {
    if !on_ac {
        return set(path, game_id, profile);
    }
    let mut all = load(path);
    all.insert(format!("{game_id}@ac"), profile);
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(&all)?)?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("claw-prof-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d.join("profiles.json")
    }

    #[test]
    fn set_get_roundtrip_and_default_removes() {
        let p = tmp("rt");
        assert_eq!(get(&p, "steam:1"), Profile::Default);
        set(&p, "steam:1", Profile::Manual(20)).unwrap();
        set(&p, "steam:2", Profile::Endurance).unwrap();
        assert_eq!(get(&p, "steam:1"), Profile::Manual(20));
        set(&p, "steam:1", Profile::Default).unwrap();
        assert_eq!(load(&p).len(), 1);
        assert!(!p.with_extension("json.tmp").exists());
    }

    #[test]
    fn power_source_profiles_fall_back_to_battery() {
        let p = tmp("ac");
        set_for(&p, "steam:1", false, Profile::Manual(15)).unwrap();
        assert_eq!(get_for(&p, "steam:1", true), Profile::Manual(15), "no own AC profile: battery one");
        set_for(&p, "steam:1", true, Profile::Manual(30)).unwrap();
        assert_eq!((get_for(&p, "steam:1", false), get_for(&p, "steam:1", true)), (Profile::Manual(15), Profile::Manual(30)));
        set_for(&p, "steam:1", true, Profile::Default).unwrap();
        assert_eq!(get_for(&p, "steam:1", true), Profile::Default, "Standard on AC is kept, not the battery profile");
        assert_eq!(get(&p, "steam:1"), Profile::Manual(15), "battery entry unchanged");
    }

    #[test]
    fn corrupt_file_is_empty() {
        let p = tmp("bad");
        std::fs::write(&p, "{x").unwrap();
        assert!(load(&p).is_empty());
    }
}
