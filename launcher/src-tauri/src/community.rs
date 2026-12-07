//! Game settings shared by other Claw owners: community/profiles.json in the source repository, read once a day.
//! Sharing happens as a GitHub issue that the user sends from the browser; the launcher uploads nothing.
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::Duration;

const URL: &str = "https://raw.githubusercontent.com/Pyresoul/claw-launcher/main/community/profiles.json";
const TTL: Duration = Duration::from_secs(24 * 3600);

/// Settings for one game; 0 = leave as it is.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Preset {
    pub watts: u32,
    pub fps: u32,
    pub hz: u32,
}

impl Preset {
    /// The file comes from the internet: only values the launcher offers itself.
    fn checked(self) -> Option<Preset> {
        let ok = (self.watts == 0 || (crate::msi::PL1_MIN..=crate::msi::PL1_MAX).contains(&self.watts)) && crate::fps::valid(self.fps) && (self.hz == 0 || (40..=120).contains(&self.hz));
        (ok && self != Preset::default()).then_some(self)
    }
}

pub fn parse(json: &[u8], id: &str) -> Option<Preset> {
    let mut all: HashMap<String, serde_json::Value> = serde_json::from_slice(json).ok()?;
    serde_json::from_value::<Preset>(all.remove(id)?).ok()?.checked()
}

pub fn get(id: &str) -> Option<Preset> {
    let path = dirs::data_local_dir()?.join("ClawLauncher").join("meta").join("community.json");
    let fresh = std::fs::metadata(&path).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e < TTL));
    if !fresh {
        if let Ok(Some(body)) = crate::artwork::http_get(URL) {
            let _ = path.parent().map(std::fs::create_dir_all);
            let _ = std::fs::write(&path, body);
        }
    }
    parse(&std::fs::read(&path).ok()?, id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_offered_values() {
        let json = br#"{"steam:1":{"watts":12,"fps":60},"steam:2":{"watts":99},"steam:3":{"fps":7},"steam:4":{},"steam:5":{"watts":"x"},"steam:6":{"hz":500}}"#;
        assert_eq!(parse(json, "steam:1"), Some(Preset { watts: 12, fps: 60, hz: 0 }));
        for bad in ["steam:2", "steam:3", "steam:4", "steam:5", "steam:6", "steam:7"] {
            assert_eq!(parse(json, bad), None, "{bad}");
        }
    }

    #[test]
    fn published_file_is_valid() {
        // Next to launcher/ in the public repository, under public/ where it is exported from.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let json = ["community", "public/community"].iter().find_map(|d| std::fs::read(root.join(d).join("profiles.json")).ok()).unwrap();
        let all: HashMap<String, Preset> = serde_json::from_slice(&json).unwrap();
        for id in all.keys() {
            assert!(parse(&json, id).is_some(), "{id}");
        }
    }
}
