//! SteamGridDB (API v2), last art source. Needs the user's own free API key in
//! %APPDATA%\ClawLauncher\settings.json as {"steamgriddb_key": "..."}; without it this source is skipped.
use std::path::Path;

/// The user's key; None if the file, the field or the value is missing.
pub fn key(settings: &Path) -> Option<String> {
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(settings).ok()?).ok()?;
    let k = v["steamgriddb_key"].as_str()?.trim();
    (!k.is_empty()).then(|| k.to_string())
}

/// Checks the key with SteamGridDB and stores it; empty = remove.
pub fn set_key(settings: &Path, key: &str) -> Result<(), String> {
    let key = key.trim();
    if !key.is_empty() {
        let answer = crate::artwork::http_get_auth(&search_url("Hades"), Some(key)).ok().flatten().ok_or("SteamGridDB: Schlüssel falsch oder keine Verbindung")?;
        if pick_id(&answer, "Hades") == Lookup::Unknown {
            return Err("SteamGridDB: Schlüssel falsch oder keine Verbindung".into());
        }
    }
    crate::store::edit_settings(settings, &[("steamgriddb_key", Some(key).filter(|k| !k.is_empty()))])
}

pub fn search_url(title: &str) -> String {
    format!("https://www.steamgriddb.com/api/v2/search/autocomplete/{}", crate::artwork::encode(title))
}

/// API URL for one art kind of a SteamGridDB game: "cover" (600x900 grid), "hero" or "logo".
pub fn asset_url(kind: &str, game: u64) -> String {
    let base = "https://www.steamgriddb.com/api/v2";
    match kind {
        "cover" => format!("{base}/grids/game/{game}?dimensions=600x900"),
        "hero" => format!("{base}/heroes/game/{game}"),
        _ => format!("{base}/logos/game/{game}"),
    }
}

#[derive(Debug, PartialEq)]
pub enum Lookup {
    Found(u64),
    /// The answer was valid but has no game with this title (cacheable).
    NotFound,
    /// Error answer or no JSON (not cached, retried later).
    Unknown,
}

/// Game id from a search answer whose name equals `title` (ignoring case, spaces and symbols).
/// Autocomplete is fuzzy, so the first hit alone could be another game.
pub fn pick_id(json: &[u8], title: &str) -> Lookup {
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(json) else { return Lookup::Unknown };
    let Some(items) = v["data"].as_array().filter(|_| v["success"].as_bool() != Some(false)) else { return Lookup::Unknown };
    let want = crate::artwork::same_title(title);
    match items.iter().find(|i| i["name"].as_str().is_some_and(|n| crate::artwork::same_title(n) == want)).and_then(|i| i["id"].as_u64()) {
        Some(id) => Lookup::Found(id),
        None => Lookup::NotFound,
    }
}

/// Image URL of the first entry of a grids/heroes/logos answer.
pub fn first_url(json: &[u8]) -> Option<String> {
    serde_json::from_slice::<serde_json::Value>(json).ok()?["data"][0]["url"].as_str().map(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_from_settings() {
        let d = std::env::temp_dir().join(format!("claw-sgdb-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d); // Windows reuses process ids
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("settings.json");
        assert_eq!(key(&p), None);
        std::fs::write(&p, r#"{"steamgriddb_key": "  "}"#).unwrap();
        assert_eq!(key(&p), None);
        std::fs::write(&p, r#"{"steamgriddb_key": " abc123 "}"#).unwrap();
        assert_eq!(key(&p), Some("abc123".into()));
    }

    #[test]
    fn urls() {
        assert_eq!(search_url("Zelda: Tears"), "https://www.steamgriddb.com/api/v2/search/autocomplete/Zelda%3A%20Tears");
        assert_eq!(asset_url("cover", 42), "https://www.steamgriddb.com/api/v2/grids/game/42?dimensions=600x900");
        assert_eq!(asset_url("hero", 42), "https://www.steamgriddb.com/api/v2/heroes/game/42");
        assert_eq!(asset_url("logo", 42), "https://www.steamgriddb.com/api/v2/logos/game/42");
    }

    #[test]
    fn pick_id_needs_the_same_title() {
        let json = br#"{"success":true,"data":[{"id":1,"name":"Zelda II"},{"id":2,"name":"The Legend of Zelda\u2122: Breath of the Wild"}]}"#;
        assert_eq!(pick_id(json, "The Legend of Zelda: Breath of the Wild"), Lookup::Found(2));
        assert_eq!(pick_id(json, "Zelda"), Lookup::NotFound, "fuzzy hits do not count");
        assert_eq!(pick_id(br#"{"success":true,"data":[]}"#, "x"), Lookup::NotFound);
        assert_eq!(pick_id(br#"{"success":false,"errors":["bad key"]}"#, "x"), Lookup::Unknown, "errors are not cached");
        assert_eq!(pick_id(b"<html>", "x"), Lookup::Unknown);
    }

    #[test]
    fn parse_answers() {
        assert_eq!(first_url(br#"{"success":true,"data":[{"id":9,"url":"https://cdn2.steamgriddb.com/grid/a.png"}]}"#), Some("https://cdn2.steamgriddb.com/grid/a.png".into()));
        assert_eq!(first_url(b"nope"), None);
    }
}
