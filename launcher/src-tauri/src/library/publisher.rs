//! Battle.net (Blizzard) and EA games from the Windows uninstall entries: their DisplayIcon is the game's exe,
//! and starting it brings up Battle.net or the EA app itself where the game needs it (probed on the Claw
//! 2026-12-06: Diablo II, C:\Program Files (x86)\Diablo II\Diablo II.exe).
use super::{Game, LaunchTarget, Scanner, Source};

pub struct UninstallEntry {
    pub key: String,
    pub name: String,
    pub publisher: String,
    pub location: String,
    pub icon: String,
}

/// Source for a publisher; None for everybody else.
fn source_of(publisher: &str) -> Option<Source> {
    match publisher.trim() {
        "Blizzard Entertainment" => Some(Source::Battlenet),
        "Electronic Arts" | "Electronic Arts, Inc." => Some(Source::Ea),
        _ => None,
    }
}

/// The launchers themselves are listed under the same publishers.
const NOT_GAMES: [&str; 4] = ["Battle.net", "EA app", "EA Desktop", "Origin"];

pub fn publisher_games(entries: &[UninstallEntry]) -> Vec<Game> {
    entries
        .iter()
        .filter(|e| !NOT_GAMES.contains(&e.name.trim()))
        .filter_map(|e| {
            let source = source_of(&e.publisher)?;
            // DisplayIcon may carry an icon index: "C:\x\Game.exe,0".
            let exe = e.icon.trim().trim_matches('"').split(',').next()?.trim().trim_matches('"').to_string();
            if !exe.to_lowercase().ends_with(".exe") {
                return None;
            }
            let prefix = if source == Source::Battlenet { "battlenet" } else { "ea" };
            Some(Game {
                id: format!("{prefix}:{}", e.key),
                title: e.name.trim().to_string(),
                source,
                launch: LaunchTarget::Exe { path: exe.clone().into(), args: vec![] },
                install_dir: Some(if e.location.trim().is_empty() { std::path::Path::new(&exe).parent()?.into() } else { e.location.trim().into() }),
                size_bytes: None,
                platform: None,
            })
        })
        .collect()
}

pub struct PublisherScanner;

impl Scanner for PublisherScanner {
    fn source(&self) -> Source {
        Source::Battlenet
    }
    fn scan(&self) -> Result<Vec<Game>, String> {
        use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        let mut entries = vec![];
        for path in [r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall", r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"] {
            let Ok(root) = hklm.open_subkey(path) else { continue };
            for key in root.enum_keys().flatten() {
                let Ok(k) = root.open_subkey(&key) else { continue };
                let get = |n: &str| k.get_value::<String, _>(n).unwrap_or_default();
                entries.push(UninstallEntry { name: get("DisplayName"), publisher: get("Publisher"), location: get("InstallLocation"), icon: get("DisplayIcon"), key });
            }
        }
        Ok(publisher_games(&entries))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(name: &str, publisher: &str, icon: &str) -> UninstallEntry {
        UninstallEntry { key: name.into(), name: name.into(), publisher: publisher.into(), location: String::new(), icon: icon.into() }
    }

    #[test]
    fn diablo_from_the_claw() {
        let mut d2 = e("Diablo II", "Blizzard Entertainment", r"C:\Program Files (x86)\Diablo II\Diablo II.exe");
        d2.location = r"C:\Program Files (x86)\Diablo II\".into();
        let g = &publisher_games(&[d2])[0];
        assert_eq!((g.id.as_str(), g.source), ("battlenet:Diablo II", Source::Battlenet));
        assert_eq!(g.launch, LaunchTarget::Exe { path: r"C:\Program Files (x86)\Diablo II\Diablo II.exe".into(), args: vec![] });
    }

    #[test]
    fn ea_icon_with_index_and_quotes() {
        let g = &publisher_games(&[e("Unravel", "Electronic Arts", r#""C:\Games\Unravel\Unravel.exe",0"#)])[0];
        assert_eq!(g.source, Source::Ea);
        assert_eq!(g.launch, LaunchTarget::Exe { path: r"C:\Games\Unravel\Unravel.exe".into(), args: vec![] });
        assert_eq!(g.install_dir, Some(r"C:\Games\Unravel".into()));
    }

    #[test]
    fn skips_launchers_other_publishers_and_non_exe_icons() {
        let list = [
            e("Battle.net", "Blizzard Entertainment", r"C:\Battle.net\Battle.net Launcher.exe"),
            e("EA app", "Electronic Arts", r"C:\EA\EADesktop.exe"),
            e("My Time at Portia", "Pathea Games", r"C:\x\Portia.exe"),
            e("Some Game", "Electronic Arts", r"C:\x\icon.ico"),
        ];
        assert!(publisher_games(&list).is_empty());
    }
}
