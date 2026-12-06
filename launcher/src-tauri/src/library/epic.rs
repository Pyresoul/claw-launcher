//! Epic Games Launcher: one JSON manifest per installed app in
//! C:\ProgramData\Epic\EpicGamesLauncher\Data\Manifests\*.item. Started through the launcher's URL scheme.
use super::{Game, LaunchTarget, Scanner, Source};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Manifest {
    display_name: String,
    app_name: String,
    install_location: String,
    #[serde(default)]
    catalog_namespace: String,
    #[serde(default)]
    catalog_item_id: String,
    #[serde(default)]
    app_categories: Vec<String>,
    #[serde(default, rename = "bIsIncompleteInstall")]
    b_is_incomplete_install: bool,
}

/// A game from one manifest; None for DLC/tools (no "games" category) and unfinished installs.
pub fn epic_game(json: &str) -> Option<Game> {
    let m: Manifest = serde_json::from_str(json).ok()?;
    if m.b_is_incomplete_install || !m.app_categories.iter().any(|c| c == "games") || m.install_location.trim().is_empty() {
        return None;
    }
    let url = format!("com.epicgames.launcher://apps/{}%3A{}%3A{}?action=launch&silent=true", m.catalog_namespace, m.catalog_item_id, m.app_name);
    Some(Game {
        id: format!("epic:{}", m.app_name),
        title: m.display_name,
        source: Source::Epic,
        launch: LaunchTarget::Url { url },
        install_dir: Some(m.install_location.into()),
        size_bytes: None,
        platform: None,
    })
}

pub struct EpicScanner;

impl Scanner for EpicScanner {
    fn source(&self) -> Source {
        Source::Epic
    }
    fn scan(&self) -> Result<Vec<Game>, String> {
        // No Epic launcher means no manifests and no games, not an error.
        let Ok(dir) = std::fs::read_dir(r"C:\ProgramData\Epic\EpicGamesLauncher\Data\Manifests") else { return Ok(vec![]) };
        Ok(dir
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("item")))
            .filter_map(|e| std::fs::read_to_string(e.path()).ok())
            .filter_map(|json| epic_game(&json))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ITEM: &str = r#"{"FormatVersion":0,"bIsIncompleteInstall":false,"DisplayName":"Hades","InstallLocation":"C:\\Program Files\\Epic Games\\Hades","LaunchExecutable":"x64\\Hades.exe","AppName":"Min","CatalogNamespace":"min","CatalogItemId":"abc123","AppCategories":["public","games","applications"]}"#;

    #[test]
    fn manifest_to_game() {
        let g = epic_game(ITEM).unwrap();
        assert_eq!((g.id.as_str(), g.title.as_str(), g.source), ("epic:Min", "Hades", Source::Epic));
        assert_eq!(g.launch, LaunchTarget::Url { url: "com.epicgames.launcher://apps/min%3Aabc123%3AMin?action=launch&silent=true".into() });
        assert_eq!(g.install_dir, Some(r"C:\Program Files\Epic Games\Hades".into()));
    }

    #[test]
    fn skips_dlc_incomplete_and_garbage() {
        assert!(epic_game(&ITEM.replace(r#""games","#, "")).is_none());
        assert!(epic_game(&ITEM.replace(r#""bIsIncompleteInstall":false"#, r#""bIsIncompleteInstall":true"#)).is_none());
        assert!(epic_game("{nope").is_none());
    }
}
