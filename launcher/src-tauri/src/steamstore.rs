//! Steam store data without an account: trailers, player categories, and the user's games that are not installed.
use crate::artwork::{encode, http_get};
use crate::library::{Game, LaunchTarget, Source};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;

const WEEK: Duration = Duration::from_secs(7 * 24 * 3600);
const DAY: Duration = Duration::from_secs(24 * 3600);
/// Apps per store request.
const BATCH: usize = 100;

fn meta_dir() -> PathBuf {
    dirs::data_local_dir().unwrap_or_else(|| PathBuf::from(".")).join("ClawLauncher").join("meta").join("steam")
}

fn items_url(ids: &[&str], request: &str) -> String {
    let ids: Vec<String> = ids.iter().map(|id| format!(r#"{{"appid":{id}}}"#)).collect();
    let json = format!(r#"{{"ids":[{}],"context":{{"language":"english","country_code":"US"}},"data_request":{request}}}"#, ids.join(","));
    format!("https://api.steampowered.com/IStoreBrowseService/GetItems/v1?input_json={}", encode(&json))
}

fn fresh(path: &Path, ttl: Duration) -> bool {
    std::fs::metadata(path).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e < ttl))
}

fn save(path: &Path, bytes: &[u8]) {
    let _ = path.parent().map(std::fs::create_dir_all);
    let _ = std::fs::write(path, bytes);
}

/// Store entry of one app (categories, trailers), cached for a week; an old copy is better than none.
pub fn item(appid: &str) -> Option<Value> {
    if appid.is_empty() || !appid.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let path = meta_dir().join(format!("store-{appid}.json"));
    let parse = |b: &[u8]| serde_json::from_slice::<Value>(b).ok().map(|v| v["response"]["store_items"][0].clone()).filter(|v| v["success"] == 1);
    if !fresh(&path, WEEK) {
        if let Ok(Some(body)) = http_get(&items_url(&[appid], r#"{"include_trailers":true}"#)) {
            if let Some(v) = parse(&body) {
                save(&path, &body);
                return Some(v);
            }
        }
    }
    parse(&std::fs::read(&path).ok()?)
}

pub fn player_categories(item: &Value) -> Vec<u64> {
    item["categories"]["supported_player_categoryids"].as_array().map(|a| a.iter().filter_map(Value::as_u64).collect()).unwrap_or_default()
}

/// Median play time of all owners in minutes (steamspy.com, free API), cached for a month.
pub fn median_minutes(appid: &str) -> Option<u32> {
    if appid.is_empty() || !appid.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let path = meta_dir().join(format!("spy-{appid}.json"));
    let parse = |b: &[u8]| serde_json::from_slice::<Value>(b).ok()?["median_forever"].as_u64();
    if !fresh(&path, WEEK * 4) {
        if let Ok(Some(body)) = http_get(&format!("https://steamspy.com/api.php?request=appdetails&appid={appid}")) {
            if parse(&body).is_some() {
                save(&path, &body);
            }
        }
    }
    // 0 = too few owners to know. Below half an hour says nothing about the game.
    parse(&std::fs::read(&path).ok()?).map(|m| m as u32).filter(|m| *m >= 30)
}

#[derive(serde::Serialize, Debug, PartialEq)]
pub struct Trailer {
    /// Adaptive stream; `clip` is the short silent preview for when it does not play.
    pub hls: Option<String>,
    pub clip: Option<String>,
}

pub fn trailer(item: &Value) -> Option<Trailer> {
    let url = |p: &Value| p.as_str().map(|p| format!("https://video.akamai.steamstatic.com/store_trailers/{p}"));
    let find = |list: &Value, key: &str, want: &str, path: &str| list.as_array().and_then(|a| a.iter().find(|e| e[key] == want)).and_then(|e| url(&e[path]));
    let t = item["trailers"]["highlights"].as_array()?.iter().find(|t| t["all_ages"] != false)?;
    let found = Trailer { hls: find(&t["adaptive_trailers"], "encoding", "hls_h264", "cdn_path"), clip: find(&t["microtrailer"], "type", "video/mp4", "filename") };
    (found.hls.is_some() || found.clip.is_some()).then_some(found)
}

/// Games (no tools, demos or DLC) of a GetItems answer.
fn games(json: &[u8]) -> Vec<Game> {
    let v: Value = serde_json::from_slice(json).unwrap_or_default();
    let game = |i: &Value| {
        let id = i["appid"].as_u64().filter(|_| i["success"] == 1 && i["type"] == 0)?;
        Some(Game {
            id: format!("steam:{id}"),
            title: i["name"].as_str()?.into(),
            source: Source::Steam,
            launch: LaunchTarget::Url { url: format!("steam://install/{id}") },
            install_dir: None,
            size_bytes: None,
            platform: None,
        })
    };
    v["response"]["store_items"].as_array().map(|a| a.iter().filter_map(game).collect()).unwrap_or_default()
}

/// Everything Steam's library has shown on this device (userdata\<id>\config\librarycache), installed or not.
/// Names come from the store once a day.
pub fn owned() -> Result<Vec<Game>, String> {
    let root = crate::library::steam::steam_root().ok_or("Steam nicht gefunden")?;
    let config = crate::playtime::newest_localconfig(&root.join("userdata")).ok_or("Steam nicht gefunden")?;
    let dir = config.parent().ok_or("Steam nicht gefunden")?.join("librarycache");
    let path = meta_dir().join("owned.json");
    let cached = || std::fs::read(&path).ok().and_then(|b| serde_json::from_slice::<Vec<Game>>(&b).ok());
    if fresh(&path, DAY) {
        if let Some(list) = cached() {
            return Ok(list);
        }
    }
    let ids: Vec<String> = std::fs::read_dir(dir)
        .map_err(|e| format!("Steam-Bibliothek nicht lesbar: {e}"))?
        .flatten()
        .filter_map(|e| e.path().file_stem()?.to_str().map(String::from))
        .filter(|id| id != "0" && id.bytes().all(|b| b.is_ascii_digit()))
        .collect();
    let mut list = vec![];
    for batch in ids.chunks(BATCH) {
        let batch: Vec<&str> = batch.iter().map(String::as_str).collect();
        match http_get(&items_url(&batch, "{}")) {
            Ok(Some(json)) => list.extend(games(&json)),
            // Half a list would hide games for a day.
            _ => return cached().ok_or("Steam-Store nicht erreichbar".into()),
        }
    }
    save(&path, &serde_json::to_vec(&list).unwrap_or_default());
    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trailer_for_all_ages() {
        let v: Value = serde_json::from_str(r#"{"trailers":{"highlights":[{"all_ages":false,"microtrailer":[{"filename":"x","type":"video/mp4"}]},
            {"all_ages":true,"microtrailer":[{"filename":"a/m.webm","type":"video/webm"},{"filename":"a/m.mp4","type":"video/mp4"}],"adaptive_trailers":[{"cdn_path":"a/h.m3u8","encoding":"hls_h264"}]}]}}"#).unwrap();
        let t = trailer(&v).unwrap();
        assert_eq!(t.hls.as_deref(), Some("https://video.akamai.steamstatic.com/store_trailers/a/h.m3u8"));
        assert_eq!(t.clip.as_deref(), Some("https://video.akamai.steamstatic.com/store_trailers/a/m.mp4"));
        assert_eq!(trailer(&Value::Null), None);
    }

    #[test]
    fn only_games() {
        let json = br#"{"response":{"store_items":[{"success":1,"type":0,"appid":7,"name":"A"},{"success":1,"type":4,"appid":8,"name":"DLC"},{"success":42,"appid":9}]}}"#;
        assert_eq!(games(json).iter().map(|g| g.id.as_str()).collect::<Vec<_>>(), ["steam:7"]);
        assert!(games(b"x").is_empty());
    }
}
