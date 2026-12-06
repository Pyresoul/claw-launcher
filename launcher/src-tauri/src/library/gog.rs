//! GOG: installed games under HKLM\SOFTWARE\WOW6432Node\GOG.com\Games\<gameID> (gameName, path, exe, launchParam).
//! GOG games are DRM-free, so they start through their own exe without GOG Galaxy.
use super::{Game, LaunchTarget, Scanner, Source};

pub struct GogEntry {
    pub id: String,
    pub name: String,
    pub path: String,
    pub exe: String,
    pub params: String,
}

pub fn gog_games(entries: &[GogEntry]) -> Vec<Game> {
    entries
        .iter()
        .filter(|e| !e.name.trim().is_empty() && !e.exe.trim().is_empty())
        .map(|e| Game {
            id: format!("gog:{}", e.id),
            title: e.name.trim().to_string(),
            source: Source::Gog,
            launch: LaunchTarget::Exe { path: e.exe.trim().into(), args: split_args(&e.params) },
            install_dir: (!e.path.trim().is_empty()).then(|| e.path.trim().into()),
            size_bytes: None,
            platform: None,
        })
        .collect()
}

/// Command line parameters split like Windows does for simple cases: whitespace separates, "double quotes"
/// group (e.g. -path "C:\My Games\x"), quotes themselves are dropped.
pub fn split_args(params: &str) -> Vec<String> {
    let (mut args, mut cur, mut quoted, mut any) = (vec![], String::new(), false, false);
    for c in params.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any {
                    args.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            c => {
                cur.push(c);
                any = true;
            }
        }
    }
    if any {
        args.push(cur);
    }
    args
}

pub struct GogScanner;

impl Scanner for GogScanner {
    fn source(&self) -> Source {
        Source::Gog
    }
    fn scan(&self) -> Result<Vec<Game>, String> {
        use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};
        let Ok(root) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\WOW6432Node\GOG.com\Games") else { return Ok(vec![]) };
        let entries: Vec<GogEntry> = root
            .enum_keys()
            .flatten()
            .filter_map(|id| {
                let k = root.open_subkey(&id).ok()?;
                let get = |n: &str| k.get_value::<String, _>(n).unwrap_or_default();
                Some(GogEntry { name: get("gameName"), path: get("path"), exe: get("exe"), params: get("launchParam"), id })
            })
            .collect();
        Ok(gog_games(&entries))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(name: &str, exe: &str) -> GogEntry {
        GogEntry { id: "1207658924".into(), name: name.into(), path: r"C:\GOG Games\Witcher".into(), exe: exe.into(), params: "-skipintro".into() }
    }

    #[test]
    fn entry_to_game() {
        let g = &gog_games(&[e("The Witcher", r"C:\GOG Games\Witcher\witcher.exe")])[0];
        assert_eq!((g.id.as_str(), g.title.as_str(), g.source), ("gog:1207658924", "The Witcher", Source::Gog));
        assert_eq!(g.launch, LaunchTarget::Exe { path: r"C:\GOG Games\Witcher\witcher.exe".into(), args: vec!["-skipintro".into()] });
    }

    #[test]
    fn quoted_parameters_stay_together() {
        assert_eq!(split_args(r#"-skipintro -path "C:\My Games\x" """#), vec!["-skipintro", "-path", r"C:\My Games\x", ""]);
        assert_eq!(split_args("  "), Vec::<String>::new());
    }

    #[test]
    fn skips_entries_without_name_or_exe() {
        assert!(gog_games(&[e("", "x.exe"), e("A", " ")]).is_empty());
    }
}
