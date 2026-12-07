use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
pub struct Played {
    pub minutes: Option<u32>,
    /// unix seconds
    pub last_played: Option<u64>,
}

/// Per-app playtime from Steam's userdata\<id>\config\localconfig.vdf (key = appid).
pub fn parse_localconfig(vdf: &str) -> HashMap<String, Played> {
    use keyvalues_parser::Obj;
    // Steam writes "Valve"/"valve" inconsistently; match keys case-insensitively.
    fn child<'a>(obj: &'a Obj<'a>, key: &str) -> Option<&'a Obj<'a>> {
        obj.iter().find(|(k, _)| k.eq_ignore_ascii_case(key))?.1.first()?.get_obj()
    }
    fn num<T: std::str::FromStr>(obj: &Obj, key: &str) -> Option<T> {
        obj.get(key)?.first()?.get_str()?.parse().ok()
    }
    let Ok(parsed) = keyvalues_parser::parse(vdf) else { return HashMap::new() };
    let root = parsed.into_vdf();
    let apps = root
        .value
        .get_obj()
        .and_then(|o| child(o, "Software"))
        .and_then(|o| child(o, "Valve"))
        .and_then(|o| child(o, "Steam"))
        .and_then(|o| child(o, "apps"));
    let Some(apps) = apps else { return HashMap::new() };
    apps.iter()
        .filter_map(|(id, v)| {
            let app = v.first()?.get_obj()?;
            Some((id.to_string(), Played { minutes: num(app, "Playtime"), last_played: num(app, "LastPlayed") }))
        })
        .collect()
}

/// localconfig.vdf of the most recently active Steam account under `userdata`.
pub fn newest_localconfig(userdata: &Path) -> Option<std::path::PathBuf> {
    std::fs::read_dir(userdata)
        .ok()?
        .flatten()
        .map(|e| e.path().join("config").join("localconfig.vdf"))
        .filter_map(|p| Some((std::fs::metadata(&p).ok()?.modified().ok()?, p)))
        .max_by_key(|(t, _)| *t)
        .map(|(_, p)| p)
}

pub type LocalconfigCache = Option<(std::path::PathBuf, std::time::SystemTime, HashMap<String, Played>)>;

/// Parses `path` only if it is a different file or changed since the cached parse.
pub fn cached_parse(
    cache: &mut LocalconfigCache,
    path: &Path,
    parse: &dyn Fn(&str) -> HashMap<String, Played>,
) -> HashMap<String, Played> {
    let Ok(mtime) = std::fs::metadata(path).and_then(|m| m.modified()) else { return HashMap::new() };
    if let Some((p, t, map)) = cache.as_ref() {
        if p == path && *t == mtime {
            return map.clone();
        }
    }
    let map = std::fs::read_to_string(path).map(|t| parse(&t)).unwrap_or_default();
    *cache = Some((path.to_path_buf(), mtime, map.clone()));
    map
}

/// Steam playtime of the active account; the multi-MB file is re-parsed only when it changed.
pub fn steam_played() -> HashMap<String, Played> {
    static CACHE: std::sync::Mutex<LocalconfigCache> = std::sync::Mutex::new(None);
    let Some(root) = crate::library::steam::steam_root() else { return HashMap::new() };
    let Some(path) = newest_localconfig(&root.join("userdata")) else { return HashMap::new() };
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    cached_parse(&mut cache, &path, &parse_localconfig)
}

/// Adds `minutes` to the game's launcher-measured playtime; atomic write.
pub fn record(path: &Path, game_id: &str, minutes: u32, ended_at: u64) -> std::io::Result<()> {
    let mut all = load(path);
    let entry = all.entry(game_id.to_string()).or_default();
    entry.minutes = Some(entry.minutes.unwrap_or(0) + minutes);
    entry.last_played = Some(ended_at);
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(&all)?)?;
    std::fs::rename(&tmp, path)
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Session {
    pub id: String,
    /// unix seconds
    pub end: u64,
    pub minutes: u32,
}

/// One line per session (sessions.jsonl) for the statistics page.
pub fn add_session(dir: &Path, id: &str, minutes: u32, end: u64) {
    use std::io::Write;
    if minutes == 0 {
        return;
    }
    let Ok(line) = serde_json::to_string(&Session { id: id.into(), end, minutes }) else { return };
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("sessions.jsonl")) {
        let _ = writeln!(f, "{line}");
    }
}

pub fn sessions(dir: &Path) -> Vec<Session> {
    std::fs::read_to_string(dir.join("sessions.jsonl")).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

/// Launcher-measured playtime; missing or corrupt file means none.
pub fn load(path: &Path) -> HashMap<String, Played> {
    std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sessions_append_and_skip_damaged_lines() {
        let d = std::env::temp_dir().join(format!("claw-sessions-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        add_session(&d, "steam:1", 12, 100);
        add_session(&d, "steam:2", 0, 110);
        std::fs::OpenOptions::new().append(true).open(d.join("sessions.jsonl")).and_then(|mut f| std::io::Write::write_all(&mut f, b"{half\n")).unwrap();
        add_session(&d, "steam:3", 5, 120);
        assert_eq!(sessions(&d).iter().map(|s| (s.id.as_str(), s.minutes)).collect::<Vec<_>>(), [("steam:1", 12), ("steam:3", 5)]);
    }

    const VDF: &str = r#""UserLocalConfigStore"
{
	"Software"
	{
		"valve"
		{
			"Steam"
			{
				"apps"
				{
					"2569760"
					{
						"LastPlayed"		"1784118381"
						"Playtime"		"33"
					}
					"553420"
					{
						"LastPlayed"		"1784070830"
						"cloud"
						{
							"last_sync_state"		"synchronized"
						}
					}
				}
			}
		}
	}
}"#;

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("claw-playtime-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d.join("playtime.json")
    }

    #[test]
    fn localconfig_reads_playtime_and_last_played() {
        let m = parse_localconfig(VDF);
        assert_eq!(m["2569760"], Played { minutes: Some(33), last_played: Some(1784118381) });
    }

    #[test]
    fn localconfig_missing_playtime_is_none() {
        let m = parse_localconfig(VDF);
        assert_eq!(m["553420"], Played { minutes: None, last_played: Some(1784070830) });
    }

    #[test]
    fn newest_localconfig_picks_latest_account() {
        let ud = tmp("userdata").parent().unwrap().join("userdata");
        for (acc, age) in [("111", 3600u64), ("222", 10)] {
            let cfg = ud.join(acc).join("config");
            std::fs::create_dir_all(&cfg).unwrap();
            let f = std::fs::File::create(cfg.join("localconfig.vdf")).unwrap();
            f.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(age)).unwrap();
        }
        assert_eq!(newest_localconfig(&ud), Some(ud.join("222").join("config").join("localconfig.vdf")));
    }

    #[test]
    fn cached_parse_reuses_until_file_changes() {
        let p = tmp("cachedparse").with_file_name("localconfig.vdf");
        std::fs::write(&p, VDF).unwrap();
        let t0 = std::time::SystemTime::now() - std::time::Duration::from_secs(100);
        std::fs::File::options().write(true).open(&p).unwrap().set_modified(t0).unwrap();
        let parses = std::cell::Cell::new(0);
        let parse = |s: &str| {
            parses.set(parses.get() + 1);
            parse_localconfig(s)
        };
        let mut cache = None;
        assert!(cached_parse(&mut cache, &p, &parse).contains_key("2569760"));
        cached_parse(&mut cache, &p, &parse);
        assert_eq!(parses.get(), 1);
        std::fs::File::options().write(true).open(&p).unwrap().set_modified(std::time::SystemTime::now()).unwrap();
        cached_parse(&mut cache, &p, &parse);
        assert_eq!(parses.get(), 2);
    }

    #[test]
    fn record_accumulates() {
        let p = tmp("acc");
        record(&p, "ubisoft:5", 10, 100).unwrap();
        record(&p, "ubisoft:5", 5, 200).unwrap();
        assert_eq!(load(&p)["ubisoft:5"], Played { minutes: Some(15), last_played: Some(200) });
    }

    #[test]
    fn load_corrupt_playtime_is_empty() {
        let p = tmp("corrupt");
        std::fs::write(&p, "{oops").unwrap();
        assert!(load(&p).is_empty());
    }
}
