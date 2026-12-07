//! Achievements for the game page. Steam: read from Steam's own files (appcache\stats, binary KeyValues), so no
//! account or key is needed; they hold what Steam last synced on this device. Retro games: retro.rs.
use crate::library::{Game, Source};
use serde::Serialize;
use std::path::Path;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Achievement {
    pub name: String,
    pub description: String,
    /// Image URL, already the grey one while locked.
    pub icon: Option<String>,
    pub unlocked: bool,
    /// Unix seconds of the unlock.
    pub time: Option<u64>,
    /// Text stays secret until unlocked.
    pub hidden: bool,
}

/// Binary KeyValues as Steam writes them.
#[derive(Debug, PartialEq)]
enum Kv {
    Map(Vec<(String, Kv)>),
    Str(String),
    Int(i32),
    /// Floats and 64-bit values: skipped, nothing here needs them.
    Other,
}

impl Kv {
    fn get(&self, key: &str) -> Option<&Kv> {
        match self {
            Kv::Map(m) => m.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v),
            _ => None,
        }
    }
    fn entries(&self) -> &[(String, Kv)] {
        if let Kv::Map(m) = self { m } else { &[] }
    }
    fn str(&self, key: &str) -> Option<&str> {
        match self.get(key) {
            Some(Kv::Str(s)) if !s.is_empty() => Some(s),
            _ => None,
        }
    }
    /// Numbers appear as int or as text, depending on the game.
    fn int(&self, key: &str) -> Option<i32> {
        match self.get(key)? {
            Kv::Int(i) => Some(*i),
            Kv::Str(s) => s.parse().ok(),
            _ => None,
        }
    }
}

fn cstr(data: &mut &[u8]) -> Option<String> {
    let end = data.iter().position(|b| *b == 0)?;
    let s = String::from_utf8_lossy(&data[..end]).into_owned();
    *data = &data[end + 1..];
    Some(s)
}

fn take<'a>(data: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
    let (head, rest) = data.split_at_checked(n)?;
    *data = rest;
    Some(head)
}

fn parse_map(data: &mut &[u8], depth: usize) -> Option<Kv> {
    if depth > 32 {
        return None; // damaged file
    }
    let mut map = vec![];
    while let Some((&kind, rest)) = data.split_first() {
        *data = rest;
        if kind == 8 {
            break;
        }
        let key = cstr(data)?;
        let value = match kind {
            0 => parse_map(data, depth + 1)?,
            1 => Kv::Str(cstr(data)?),
            2 => Kv::Int(i32::from_le_bytes(take(data, 4)?.try_into().ok()?)),
            3 | 4 | 6 => take(data, 4).map(|_| Kv::Other)?,
            7 | 10 => take(data, 8).map(|_| Kv::Other)?,
            _ => return None,
        };
        map.push((key, value));
    }
    Some(Kv::Map(map))
}

/// Text in the wanted language; some games store a plain string instead of one text per language.
fn text(display: &Kv, key: &str, english: bool) -> String {
    let own = display.get(key).and_then(|t| t.str(if english { "english" } else { "german" }).or_else(|| t.str("english")));
    own.or_else(|| display.str(key)).unwrap_or_default().to_string()
}

/// Achievements of one app from Steam's schema and the user's stats file (None or damaged = nothing unlocked).
pub fn parse_steam(appid: &str, schema: &[u8], user: Option<&[u8]>, english: bool) -> Option<Vec<Achievement>> {
    let schema = parse_map(&mut { schema }, 0)?;
    let user = user.and_then(|u| parse_map(&mut { u }, 0));
    let user = user.as_ref().and_then(|u| u.get("cache"));
    let mut out = vec![];
    for (stat, def) in schema.get(appid)?.get("stats")?.entries() {
        let Some(bits) = def.get("bits") else { continue };
        let mine = user.and_then(|u| u.get(stat));
        let data = mine.and_then(|m| m.int("data")).unwrap_or(0) as u32;
        let times = mine.and_then(|m| m.get("AchievementTimes"));
        for (n, bit) in bits.entries() {
            let Some(display) = bit.get("display") else { continue };
            let index = bit.int("bit").or_else(|| n.parse().ok()).unwrap_or(0) as u32;
            let unlocked = index < 32 && data & (1 << index) != 0;
            let file = if unlocked { display.str("icon") } else { display.str("icon_gray").or_else(|| display.str("icon")) };
            out.push(Achievement {
                name: text(display, "name", english),
                description: text(display, "desc", english),
                icon: file.map(|f| format!("https://cdn.cloudflare.steamstatic.com/steamcommunity/public/images/apps/{appid}/{f}")),
                unlocked,
                time: times.filter(|_| unlocked).and_then(|t| t.int(&index.to_string())).filter(|t| *t > 0).map(|t| t as u64),
                hidden: display.int("hidden") == Some(1),
            });
        }
    }
    Some(out)
}

fn steam(appid: &str, root: &Path, english: bool) -> Option<Vec<Achievement>> {
    let account = crate::playtime::newest_localconfig(&root.join("userdata"))?;
    let account = account.parent()?.parent()?.file_name()?.to_str()?.to_string();
    let dir = root.join("appcache").join("stats");
    let schema = std::fs::read(dir.join(format!("UserGameStatsSchema_{appid}.bin"))).ok()?;
    let user = std::fs::read(dir.join(format!("UserGameStats_{account}_{appid}.bin"))).ok();
    parse_steam(appid, &schema, user.as_deref(), english)
}

/// Newest unlock first, then the open ones in the game's own order, secret ones last.
pub fn sort(list: &mut [Achievement]) {
    list.sort_by_key(|a| (!a.unlocked, std::cmp::Reverse(a.time), a.hidden));
}

/// Ok(None): this game has no achievements, or none are known.
pub fn for_game(game: &Game, english: bool) -> Result<Option<Vec<Achievement>>, String> {
    let list = match game.source {
        Source::Steam => crate::library::steam::steam_root().and_then(|root| steam(game.id.trim_start_matches("steam:"), &root, english)),
        Source::Emulator => crate::retro::achievements(game)?,
        _ => None,
    };
    Ok(list.filter(|l| !l.is_empty()).map(|mut l| {
        sort(&mut l);
        l
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(k: &str, v: &str) -> Vec<u8> {
        [b"\x01", k.as_bytes(), b"\0", v.as_bytes(), b"\0"].concat()
    }
    fn i(k: &str, v: i32) -> Vec<u8> {
        [b"\x02", k.as_bytes(), b"\0", &v.to_le_bytes()[..]].concat()
    }
    fn m(k: &str, parts: &[Vec<u8>]) -> Vec<u8> {
        [b"\0", k.as_bytes(), b"\0", &parts.concat()[..], b"\x08"].concat()
    }

    fn schema() -> Vec<u8> {
        let lang = |k: &str, de: &str, en: &str| m(k, &[s("german", de), s("english", en), s("token", "X")]);
        let bit = |n: &str, parts: &[Vec<u8>]| m(n, &[s("name", "ID"), i("bit", n.parse().unwrap()), m("display", parts)]);
        let bits = m("bits", &[
            bit("0", &[lang("name", "Erster", "First"), lang("desc", "Tu es", "Do it"), s("hidden", "0"), s("icon", "a.jpg"), s("icon_gray", "a0.jpg")]),
            bit("3", &[lang("name", "Geheim", "Secret"), s("hidden", "1"), s("icon", "b.jpg"), s("icon_gray", "b0.jpg")]),
            bit("31", &[s("name", "Plain"), s("desc", "Text"), s("icon", "c.jpg")]),
        ]);
        let stat = m("1", &[s("type", "INT"), s("name", "Deaths")]);
        [m("42", &[m("stats", &[stat, m("2", &[s("type", "4"), bits])])]), vec![8]].concat()
    }

    #[test]
    fn steam_files_give_names_and_unlocks() {
        let user = [m("cache", &[i("crc", 1), m("2", &[i("data", i32::MIN | 1), m("AchievementTimes", &[i("0", 1700), i("31", 1800)])])]), vec![8]].concat();
        let mut l = parse_steam("42", &schema(), Some(&user), false).unwrap();
        sort(&mut l);
        assert_eq!(l.iter().map(|a| (a.name.as_str(), a.unlocked, a.time)).collect::<Vec<_>>(), [("Plain", true, Some(1800)), ("Erster", true, Some(1700)), ("Geheim", false, None)]);
        assert_eq!(l[1].description, "Tu es");
        assert_eq!(l[1].icon.as_deref(), Some("https://cdn.cloudflare.steamstatic.com/steamcommunity/public/images/apps/42/a.jpg"));
        assert!(l[2].hidden && l[2].icon.as_deref().unwrap().ends_with("/b0.jpg"));
        assert_eq!(parse_steam("42", &schema(), None, true).unwrap()[0].name, "First");
    }

    #[test]
    fn damaged_files_do_not_panic() {
        let full = schema();
        for n in 0..full.len() {
            let _ = parse_steam("42", &full[..n], Some(&full[n..]), false);
        }
        assert_eq!(parse_steam("42", &b"\0a\0".repeat(100), None, false), None);
        assert_eq!(parse_steam("7", &full, None, false), None);
    }

    /// Real Steam files: ACH_DIR with schema_<appid>.bin and user_<appid>.bin. Run with `-- --ignored`.
    #[test]
    #[ignore]
    fn live_files() {
        let dir = std::path::PathBuf::from(std::env::var("ACH_DIR").unwrap());
        for f in std::fs::read_dir(&dir).unwrap().flatten() {
            let name = f.file_name().into_string().unwrap();
            let Some(id) = name.strip_prefix("schema_").and_then(|n| n.strip_suffix(".bin")) else { continue };
            let user = std::fs::read(dir.join(format!("user_{id}.bin"))).ok();
            let l = parse_steam(id, &std::fs::read(f.path()).unwrap(), user.as_deref(), false).unwrap();
            println!("{id}: {} of {}; {:?}", l.iter().filter(|a| a.unlocked).count(), l.len(), l.iter().find(|a| a.unlocked).or(l.first()));
        }
    }
}
