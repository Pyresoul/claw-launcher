use crate::library::{Game, Source};
use crate::playtime;
use serde::Serialize;
use std::path::PathBuf;

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct GameMeta {
    pub description: Option<String>,
    pub minutes: Option<u32>,
    pub last_played: Option<u64>,
    pub size_bytes: Option<u64>,
}

/// `short_description` from a Steam appdetails response, HTML removed and entities decoded.
pub fn short_description(appdetails_json: &str, appid: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(appdetails_json).ok()?;
    let raw = v.get(appid)?.get("data")?.get("short_description")?.as_str()?;
    let mut text = String::with_capacity(raw.len());
    let mut in_tag = false;
    for c in raw.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => text.push(c),
            _ => {}
        }
    }
    let text = text
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&");
    let text = text.trim().to_string();
    (!text.is_empty()).then_some(text)
}

fn local_dir(sub: &str) -> PathBuf {
    dirs::data_local_dir().unwrap_or_else(|| PathBuf::from(".")).join("ClawLauncher").join(sub)
}

/// Cached description; fetched once from the Steam store (German). Failures are not cached.
fn steam_description(appid: &str, english: bool) -> Option<String> {
    let path = local_dir("meta").join("steam").join(format!("{appid}{}.json", if english { "-en" } else { "" }));
    if let Ok(cached) = std::fs::read_to_string(&path) {
        return short_description(&cached, appid);
    }
    let url = format!("https://store.steampowered.com/api/appdetails?appids={appid}&l={}&filters=basic", if english { "english" } else { "german" });
    let body = crate::artwork::http_get(&url).ok()??;
    let json = String::from_utf8(body).ok()?;
    let desc = short_description(&json, appid);
    if desc.is_some() {
        let _ = std::fs::create_dir_all(path.parent()?).and_then(|_| std::fs::write(&path, &json));
    }
    desc
}

/// Infos for the detail page. Steam playtime wins over the launcher's own measurement.
pub fn meta_for(game: &Game, english: bool) -> GameMeta {
    let own = playtime::load(&crate::store::data_dir().join("playtime.json")).get(&game.id).copied().unwrap_or_default();
    let (played, description) = if game.source == Source::Steam {
        let appid = game.id.trim_start_matches("steam:");
        let steam = playtime::steam_played().get(appid).copied().unwrap_or_default();
        let played = playtime::Played {
            minutes: steam.minutes.or(own.minutes),
            last_played: steam.last_played.max(own.last_played),
        };
        (played, steam_description(appid, english))
    } else {
        (own, None)
    };
    GameMeta { description, minutes: played.minutes, last_played: played.last_played, size_bytes: game.size_bytes }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn description_strips_html() {
        let json = r#"{"553420":{"success":true,"data":{"short_description":"Erkunde <b>TUNIC</b> &amp; mehr"}}}"#;
        assert_eq!(short_description(json, "553420").as_deref(), Some("Erkunde TUNIC & mehr"));
    }

    #[test]
    fn description_missing_is_none() {
        assert_eq!(short_description(r#"{"1":{"success":false}}"#, "1"), None);
        assert_eq!(short_description("not json", "1"), None);
    }
}
