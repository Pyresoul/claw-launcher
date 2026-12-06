use super::{Game, LaunchTarget, Scanner, Source};

/// (id, InstallDir) pairs from HKLM\SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs.
pub fn ubisoft_games(installs: &[(String, String)]) -> Vec<Game> {
    installs
        .iter()
        .filter(|(_, dir)| !dir.trim().is_empty())
        .filter_map(|(id, dir)| {
            let title = std::path::Path::new(dir.trim()).file_name()?.to_string_lossy().into_owned();
            Some(Game {
                id: format!("ubisoft:{id}"),
                title,
                source: Source::Ubisoft,
                launch: LaunchTarget::Url { url: format!("uplay://launch/{id}/0") },
                install_dir: Some(dir.into()),
                size_bytes: None,
                platform: None,
            })
        })
        .collect()
}

pub struct UbisoftScanner;

impl Scanner for UbisoftScanner {
    fn source(&self) -> Source {
        Source::Ubisoft
    }
    fn scan(&self) -> Result<Vec<Game>, String> {
        use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};
        // No Ubisoft Connect installed means no games, not an error.
        let Ok(root) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs") else {
            return Ok(vec![]);
        };
        let installs: Vec<(String, String)> = root
            .enum_keys()
            .flatten()
            .filter_map(|id| Some((id.clone(), root.open_subkey(&id).ok()?.get_value::<String, _>("InstallDir").ok()?)))
            .collect();
        Ok(ubisoft_games(&installs))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn ubisoft_maps_entry() {
        let g = ubisoft_games(&[("5059".into(), "C:/Games/Assassin's Creed Valhalla/".into())]);
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].id, "ubisoft:5059");
        assert_eq!(g[0].title, "Assassin's Creed Valhalla");
        assert_eq!(g[0].source, Source::Ubisoft);
        assert_eq!(g[0].launch, LaunchTarget::Url { url: "uplay://launch/5059/0".into() });
        assert_eq!(g[0].install_dir, Some(PathBuf::from("C:/Games/Assassin's Creed Valhalla/")));
    }

    #[test]
    fn ubisoft_skips_empty_installdir() {
        assert!(ubisoft_games(&[("1".into(), "".into()), ("2".into(), "  ".into())]).is_empty());
    }
}
