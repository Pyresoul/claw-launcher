//! RetroAchievements (web API v1) for ROM games. Shows the progress of the user's own account: user name and web API
//! key are in %APPDATA%\ClawLauncher\settings.json. Unlocking happens in the emulator, which has its own sign-in.
//! The API takes the key as a URL parameter, so request URLs must never be logged or shown.
use crate::achievements::Achievement;
use crate::artwork::{encode, http_get, same_title};
use crate::library::Game;
use serde_json::Value;
use std::path::{Path, PathBuf};

const API: &str = "https://retroachievements.org/API";
const OFFLINE: &str = "RetroAchievements nicht erreichbar";
/// The list of games with achievements per console changes slowly.
const LIST_TTL: std::time::Duration = std::time::Duration::from_secs(7 * 24 * 3600);

/// RetroAchievements console ids for the launcher's systems (roms.rs); the others have no achievements there.
fn consoles(platform: &str) -> &'static [u32] {
    match platform {
        "Game Boy" => &[4, 6],
        "Game Boy Advance" => &[5],
        "PlayStation" => &[12],
        "Nintendo DS" => &[18],
        "PlayStation 2" => &[21],
        "Dreamcast" => &[40],
        "PSP" => &[41],
        _ => &[],
    }
}

fn settings_path() -> PathBuf {
    crate::store::data_dir().join("settings.json")
}

pub fn account(settings: &Path) -> Option<(String, String)> {
    let v: Value = serde_json::from_slice(&std::fs::read(settings).ok()?).ok()?;
    let get = |k: &str| v[k].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    Some((get("retroachievements_user")?, get("retroachievements_key")?))
}

/// Stores or removes the account; other settings stay.
pub fn save_account(settings: &Path, account: Option<(&str, &str)>) -> Result<(), String> {
    crate::store::edit_settings(settings, &[("retroachievements_user", account.map(|a| a.0)), ("retroachievements_key", account.map(|a| a.1))])
}

pub fn user() -> Option<String> {
    account(&settings_path()).map(|(u, _)| u)
}

/// Checks the account with RetroAchievements and stores it. Empty user name = disconnect.
pub fn connect(user: &str, key: &str) -> Result<Option<String>, String> {
    let (user, key) = (user.trim(), key.trim());
    if user.is_empty() {
        return save_account(&settings_path(), None).map(|_| None);
    }
    let url = format!("{API}/API_GetUserProfile.php?u={}&y={}", encode(user), encode(key));
    // A wrong key answers 401 and a wrong name 404; http_get does not tell 401 from being offline.
    let name = http_get(&url)
        .map_err(|_| "RetroAchievements: Schlüssel falsch oder keine Verbindung")?
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v["User"].as_str().map(str::to_string))
        .ok_or("RetroAchievements: Benutzername nicht gefunden")?;
    save_account(&settings_path(), Some((&name, key)))?;
    Ok(Some(name))
}

/// "Legend of Zelda, The: Oracle" style articles and " - " / ":" differences must not prevent a match.
fn norm(title: &str) -> String {
    let t = title.to_lowercase();
    let t = [", the", ", a", ", an", ", die", ", der", ", das"].iter().fold(t, |t, a| match t.find(a) {
        // Only as a whole word: "X, The" or "X, The: Y".
        Some(i) if !t[i + a.len()..].starts_with(char::is_alphanumeric) => format!("{}{}", &t[..i], &t[i + a.len()..]),
        _ => t,
    });
    let t = ["the ", "a ", "an "].iter().find_map(|a| t.strip_prefix(a)).unwrap_or(&t).to_string();
    same_title(&t)
}

/// Game id by title. Subsets and hacks ("~Hack~ …", "… [Subset - …]") are other games.
pub fn find(list: &[u8], title: &str) -> Option<u64> {
    let v: Value = serde_json::from_slice(list).ok()?;
    let want = norm(title);
    v.as_array()?
        .iter()
        .find(|g| g["Title"].as_str().is_some_and(|t| !t.starts_with('~') && !t.contains("[Subset") && t.split('|').any(|t| norm(t) == want)))?["ID"]
        .as_u64()
}

/// "2016-03-12 17:47:29" (UTC) as unix seconds.
fn unix(date: &str) -> Option<u64> {
    let n: Vec<i64> = date.split(|c: char| !c.is_ascii_digit()).map(|p| p.parse().ok()).collect::<Option<_>>()?;
    let [y, m, d, h, min, s] = n[..] else { return None };
    let (y, m) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let days = 365 * y + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + d - 1 - 719_468;
    u64::try_from(days * 86400 + h * 3600 + min * 60 + s).ok()
}

pub fn parse_progress(json: &[u8]) -> Option<Vec<Achievement>> {
    let v: Value = serde_json::from_slice(json).ok()?;
    // An empty list arrives as [] instead of {}.
    let mut all: Vec<&Value> = v["Achievements"].as_object().map(|m| m.values().collect()).unwrap_or_default();
    all.sort_by_key(|a| (a["DisplayOrder"].as_i64(), a["ID"].as_i64()));
    let list = all.into_iter().map(|a| {
        let time = a["DateEarned"].as_str().or(a["DateEarnedHardcore"].as_str());
        let badge = a["BadgeName"].as_str().filter(|b| !b.is_empty());
        Achievement {
            name: a["Title"].as_str().unwrap_or_default().into(),
            description: a["Description"].as_str().unwrap_or_default().into(),
            icon: badge.map(|b| format!("https://media.retroachievements.org/Badge/{b}{}.png", if time.is_some() { "" } else { "_lock" })),
            unlocked: time.is_some(),
            time: time.and_then(unix),
            hidden: false,
        }
    });
    Some(list.collect())
}

/// Cached game list of one console; an old copy is better than none.
fn game_list(console: u32, key: &str) -> Option<Vec<u8>> {
    let path = dirs::data_local_dir()?.join("ClawLauncher").join("meta").join("retro").join(format!("{console}.json"));
    let fresh = std::fs::metadata(&path).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e < LIST_TTL));
    if !fresh {
        let body = http_get(&format!("{API}/API_GetGameList.php?i={console}&f=1&y={}", encode(key))).ok().flatten();
        if let Some(body) = body.filter(|b| serde_json::from_slice::<Value>(b).is_ok_and(|v| v.is_array())) {
            let _ = std::fs::create_dir_all(path.parent()?).and_then(|_| std::fs::write(&path, &body));
            return Some(body);
        }
    }
    std::fs::read(&path).ok()
}

/// Ok(None): no account, console without achievements, or the game is not listed.
pub fn achievements(game: &Game) -> Result<Option<Vec<Achievement>>, String> {
    let consoles = consoles(game.platform.as_deref().unwrap_or_default());
    let Some((user, key)) = account(&settings_path()).filter(|_| !consoles.is_empty()) else { return Ok(None) };
    for c in consoles {
        let list = game_list(*c, &key).ok_or(OFFLINE)?;
        if let Some(id) = find(&list, &game.title) {
            let body = http_get(&format!("{API}/API_GetGameInfoAndUserProgress.php?g={id}&u={}&y={}", encode(&user), encode(&key))).ok().flatten().ok_or(OFFLINE)?;
            return parse_progress(&body).map(Some).ok_or(OFFLINE.into());
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_match_across_spellings() {
        let list = r#"[{"Title":"~Hack~ Metroid Fusion","ID":1},{"Title":"Metroid Fusion [Subset - Bonus]","ID":2},{"Title":"Metroid Fusion","ID":3},
            {"Title":"Legend of Zelda, The: The Minish Cap","ID":4},{"Title":"Rockman X4 | Mega Man X4","ID":5},{"Title":"Pokemon Emerald Version","ID":6}]"#.as_bytes();
        assert_eq!(find(list, "Metroid Fusion"), Some(3));
        assert_eq!(find(list, "The Legend of Zelda - The Minish Cap"), Some(4));
        assert_eq!(find(list, "Legend of Zelda, The - The Minish Cap"), Some(4));
        assert_eq!(find(list, "Mega Man X4"), Some(5));
        assert_eq!(find(list, "Pokemon - Emerald Version"), Some(6));
        assert_eq!(find(list, "Metroid"), None);
        assert_eq!(find(b"{}", "Metroid"), None);
    }

    #[test]
    fn progress_in_display_order() {
        let json = br#"{"Achievements":{"9":{"ID":9,"Title":"B","Description":"b","BadgeName":"250336","DisplayOrder":2,"DateEarned":"2016-03-12 17:47:29"},"10":{"ID":10,"Title":"A","Description":"a","BadgeName":"1","DisplayOrder":1}}}"#;
        let l = parse_progress(json).unwrap();
        assert_eq!((l[0].name.as_str(), l[0].unlocked, l[0].icon.as_deref()), ("A", false, Some("https://media.retroachievements.org/Badge/1_lock.png")));
        assert_eq!((l[1].unlocked, l[1].time, l[1].icon.as_deref()), (true, Some(1_457_804_849), Some("https://media.retroachievements.org/Badge/250336.png")));
        assert_eq!(parse_progress(br#"{"Achievements":[]}"#), Some(vec![]));
        assert_eq!(unix("1970-01-01 00:00:01"), Some(1));
        assert_eq!(unix("bald"), None);
    }

    #[test]
    fn account_keeps_other_settings() {
        let d = std::env::temp_dir().join(format!("claw-retro-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("settings.json");
        std::fs::write(&f, r#"{"steamgriddb_key":"k"}"#).unwrap();
        save_account(&f, Some(("me", "secret"))).unwrap();
        assert_eq!(account(&f), Some(("me".into(), "secret".into())));
        assert_eq!(crate::sgdb::key(&f).as_deref(), Some("k"));
        save_account(&f, None).unwrap();
        assert_eq!((account(&f), crate::sgdb::key(&f).as_deref()), (None, Some("k")));
        std::fs::write(&f, "{broken").unwrap();
        assert!(save_account(&f, None).is_err());
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "{broken");
    }
}
