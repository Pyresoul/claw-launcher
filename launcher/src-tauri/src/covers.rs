//! Covers the user picked by hand: from SteamGridDB (needs the key from settings.json) or from the own pictures in
//! Pictures\Claw Launcher. The chosen image is copied to %APPDATA%\ClawLauncher\art\custom\<game>.
use crate::library::{Game, Source};
use serde::Serialize;
use std::path::{Path, PathBuf};

const EXTS: [&str; 4] = ["png", "jpg", "jpeg", "webp"];
const API: &str = "https://www.steamgriddb.com/api/v2";
/// Upright covers without animations.
const FILTER: &str = "dimensions=600x900,342x482,660x930&types=static";

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct CoverOption {
    /// What set() takes back: image URL or file path.
    pub source: String,
    /// Small preview: image URL or file path.
    pub thumb: String,
    pub local: bool,
}

/// The user's own cover images.
pub fn pictures() -> Option<PathBuf> {
    dirs::picture_dir().map(|d| d.join("Claw Launcher"))
}

fn custom_dir(id: &str) -> PathBuf {
    crate::store::data_dir().join("art").join("custom").join(crate::artwork::cache_key(id))
}

fn images(dir: &Path) -> Vec<PathBuf> {
    let is_image = |p: &PathBuf| p.is_file() && p.extension().and_then(|e| e.to_str()).is_some_and(|e| EXTS.contains(&e.to_lowercase().as_str()));
    let mut list: Vec<PathBuf> = std::fs::read_dir(dir).map(|r| r.flatten().map(|e| e.path()).filter(is_image).collect()).unwrap_or_default();
    list.sort();
    list
}

/// Pictures\Claw Launcher\hintergrund.* or background.*: the user's own background.
pub fn background() -> Option<PathBuf> {
    images(&pictures()?).into_iter().find(|p| is_background(p))
}

fn is_background(p: &Path) -> bool {
    p.file_stem().is_some_and(|s| s.eq_ignore_ascii_case("hintergrund") || s.eq_ignore_ascii_case("background"))
}

/// The picked cover, if there is one.
pub fn custom(id: &str) -> Option<PathBuf> {
    images(&custom_dir(id)).into_iter().next()
}

/// Entries of a SteamGridDB grids answer.
fn grids(json: &[u8]) -> Vec<CoverOption> {
    let v: serde_json::Value = serde_json::from_slice(json).unwrap_or_default();
    let entry = |g: &serde_json::Value| Some(CoverOption { source: g["url"].as_str()?.into(), thumb: g["thumb"].as_str().or(g["url"].as_str())?.into(), local: false });
    v["data"].as_array().map(|a| a.iter().filter_map(entry).collect()).unwrap_or_default()
}

/// Best three search hits; the one with the same title first.
fn search_ids(json: &[u8], title: &str) -> Vec<u64> {
    let v: serde_json::Value = serde_json::from_slice(json).unwrap_or_default();
    let want = crate::artwork::same_title(title);
    let mut hits: Vec<(bool, u64)> = v["data"]
        .as_array()
        .map(|a| a.iter().filter_map(|g| Some((g["name"].as_str().map(crate::artwork::same_title).as_deref() != Some(&want), g["id"].as_u64()?))).collect())
        .unwrap_or_default();
    hits.sort_by_key(|h| h.0); // stable: keeps SteamGridDB's order otherwise
    hits.into_iter().take(3).map(|h| h.1).collect()
}

/// Own pictures first, then SteamGridDB. Without a key only the own pictures.
pub fn options(game: &Game) -> Result<Vec<CoverOption>, String> {
    let mut out: Vec<CoverOption> = pictures()
        .map(|d| images(&d))
        .unwrap_or_default()
        .into_iter()
        .filter(|p| !is_background(p))
        .map(|p| p.to_string_lossy().into_owned())
        .map(|p| CoverOption { source: p.clone(), thumb: p, local: true })
        .collect();
    let Some(key) = crate::sgdb::key(&crate::store::data_dir().join("settings.json")) else { return Ok(out) };
    let get = |url: &str| crate::artwork::http_get_auth(url, Some(&key));
    let mut online = vec![];
    if game.source == Source::Steam {
        // Not every Steam app is known there: 404, then the search decides.
        if let Ok(Some(json)) = get(&format!("{API}/grids/steam/{}?{FILTER}", game.id.trim_start_matches("steam:"))) {
            online = grids(&json);
        }
    }
    if online.is_empty() {
        match get(&crate::sgdb::search_url(&game.title)) {
            Ok(json) => {
                for id in search_ids(&json.unwrap_or_default(), &game.title) {
                    online.extend(get(&format!("{API}/grids/game/{id}?{FILTER}")).ok().flatten().map(|j| grids(&j)).unwrap_or_default());
                }
            }
            Err(()) if out.is_empty() => return Err("SteamGridDB nicht erreichbar".into()),
            Err(()) => {}
        }
    }
    out.extend(online.into_iter().take(60));
    Ok(out)
}

/// File extension from the image's first bytes; None = no supported image.
fn kind(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("png"),
        [0xFF, 0xD8, 0xFF, ..] => Some("jpg"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("webp"),
        _ => None,
    }
}

/// Puts `bytes` in place of an earlier pick. The name changes with the content, so the interface shows it at once.
fn store(dir: &Path, bytes: &[u8]) -> Result<(), String> {
    let ext = kind(bytes).ok_or("Das ist kein PNG-, JPG- oder WebP-Bild")?;
    let hash = bytes.iter().fold(0xcbf29ce484222325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x100000001b3));
    let new = dir.join(format!("{hash:016x}.{ext}"));
    let tmp = dir.join("new.tmp");
    std::fs::create_dir_all(dir).and_then(|_| std::fs::write(&tmp, bytes)).and_then(|_| std::fs::rename(&tmp, &new)).map_err(|e| format!("Nicht gespeichert: {e}"))?;
    for old in images(dir).into_iter().filter(|p| *p != new) {
        let _ = std::fs::remove_file(old);
    }
    Ok(())
}

/// Only images that options() can offer.
fn allowed(source: &str, pictures: Option<&Path>) -> bool {
    let host = source.strip_prefix("https://").and_then(|s| s.split('/').next());
    host.is_some_and(|h| h == "steamgriddb.com" || h.ends_with(".steamgriddb.com")) || pictures.is_some_and(|d| images(d).iter().any(|p| p.as_os_str() == source))
}

/// Sets the cover of a game; None = back to the automatic one.
pub fn set(game: &Game, source: Option<&str>) -> Result<(), String> {
    let dir = custom_dir(&game.id);
    let Some(source) = source else {
        for old in images(&dir) {
            std::fs::remove_file(old).map_err(|e| format!("Nicht gespeichert: {e}"))?;
        }
        return Ok(());
    };
    if !allowed(source, pictures().as_deref()) {
        return Err("Dieses Bild wird nicht angeboten".into());
    }
    let bytes = if source.starts_with("https://") {
        crate::artwork::http_get(source).ok().flatten().ok_or("Download fehlgeschlagen")?
    } else {
        std::fs::read(source).map_err(|e| format!("Bild nicht lesbar: {e}"))?
    };
    store(&dir, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 1];
    const JPG: &[u8] = &[0xFF, 0xD8, 0xFF, 1];

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("claw-covers-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn a_new_pick_replaces_the_old_one() {
        let d = tmp("store");
        store(&d, PNG).unwrap();
        store(&d, JPG).unwrap();
        assert_eq!(images(&d).len(), 1);
        assert_eq!(std::fs::read(&images(&d)[0]).unwrap(), JPG);
        assert!(store(&d, b"<html>").is_err());
        assert_eq!(images(&d).len(), 1, "a bad image keeps the old cover");
    }

    #[test]
    fn only_offered_images() {
        let d = tmp("allowed");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a.PNG"), PNG).unwrap();
        std::fs::write(d.join("b.txt"), b"x").unwrap();
        let own = |n: &str| allowed(d.join(n).to_str().unwrap(), Some(&d));
        assert!(own("a.PNG") && !own("b.txt") && !own("c.png"));
        assert!(allowed("https://cdn2.steamgriddb.com/grid/a.png", None));
        assert!(!allowed("https://evil-steamgriddb.com/a.png", None) && !allowed("https://example.com/?steamgriddb.com", None) && !allowed("http://cdn2.steamgriddb.com/a.png", None));
    }

    #[test]
    fn parse_answers() {
        let json = br#"{"success":true,"data":[{"id":1,"url":"https://cdn2.steamgriddb.com/grid/a.png","thumb":"https://cdn2.steamgriddb.com/thumb/a.jpg"},{"id":2}]}"#;
        assert_eq!(grids(json), [CoverOption { source: "https://cdn2.steamgriddb.com/grid/a.png".into(), thumb: "https://cdn2.steamgriddb.com/thumb/a.jpg".into(), local: false }]);
        assert_eq!(grids(b"<html>"), []);
        let hits = br#"{"data":[{"id":1,"name":"Pin"},{"id":2,"name":"Cult"},{"id":3,"name":"Cult of PiN"},{"id":4,"name":"X"}]}"#;
        assert_eq!(search_ids(hits, "Cult of Pin"), [3, 1, 2]);
    }
}
