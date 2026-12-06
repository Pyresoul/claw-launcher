//! Favorites and hidden games (marks.json), plus the last-played time of every game for the "Zuletzt" tab.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
use std::path::Path;

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub struct Stored {
    #[serde(default)]
    pub favorites: BTreeSet<String>,
    #[serde(default)]
    pub hidden: BTreeSet<String>,
}

#[derive(Deserialize, Clone, Copy, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Mark {
    Favorite,
    Hidden,
}

pub fn load(path: &Path) -> Stored {
    std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn set(path: &Path, id: &str, mark: Mark, on: bool) -> std::io::Result<()> {
    let mut s = load(path);
    let set = match mark {
        Mark::Favorite => &mut s.favorites,
        Mark::Hidden => &mut s.hidden,
    };
    if on {
        set.insert(id.to_string());
    } else {
        set.remove(id);
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(&s)?)?;
    std::fs::rename(&tmp, path)
}

/// Last-played unix time per game id: the newer of Steam's own record and the launcher's (see meta::meta_for).
pub fn last_played(ids: &[String], steam: &HashMap<String, crate::playtime::Played>, own: &HashMap<String, crate::playtime::Played>) -> HashMap<String, u64> {
    ids.iter()
        .filter_map(|id| {
            let s = id.strip_prefix("steam:").and_then(|appid| steam.get(appid)).and_then(|p| p.last_played);
            let o = own.get(id).and_then(|p| p.last_played);
            s.max(o).filter(|&t| t > 0).map(|t| (id.clone(), t))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::playtime::Played;

    #[test]
    fn set_and_clear_marks() {
        let d = std::env::temp_dir().join(format!("claw-marks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("marks.json");
        set(&p, "steam:1", Mark::Favorite, true).unwrap();
        set(&p, "steam:2", Mark::Hidden, true).unwrap();
        set(&p, "steam:1", Mark::Favorite, true).unwrap();
        assert_eq!(load(&p).favorites.len(), 1);
        set(&p, "steam:2", Mark::Hidden, false).unwrap();
        let s = load(&p);
        assert!(s.favorites.contains("steam:1") && s.hidden.is_empty());
    }

    #[test]
    fn last_played_takes_the_newer_record() {
        let played = |t| Played { minutes: None, last_played: Some(t) };
        let steam = HashMap::from([("10".to_string(), played(500))]);
        let own = HashMap::from([("steam:10".to_string(), played(700)), ("manual:x".to_string(), played(300)), ("manual:z".to_string(), played(0))]);
        let ids = ["steam:10", "manual:x", "manual:y", "manual:z"].map(String::from);
        let m = last_played(&ids, &steam, &own);
        assert_eq!(m.get("steam:10"), Some(&700));
        assert_eq!(m.get("manual:x"), Some(&300));
        assert_eq!(m.len(), 2);
    }
}
