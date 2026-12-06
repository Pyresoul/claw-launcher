use super::{Game, LaunchTarget, Scanner, Source};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ManualEntry {
    pub title: String,
    pub exe: PathBuf,
    #[serde(default)]
    pub args: Vec<String>,
}

pub fn manual_games(entries: &[ManualEntry]) -> Vec<Game> {
    entries
        .iter()
        .map(|e| Game {
            id: format!("manual:{}", e.exe.to_string_lossy().to_lowercase()),
            title: e.title.clone(),
            source: Source::Manual,
            launch: LaunchTarget::Exe { path: e.exe.clone(), args: e.args.clone() },
            install_dir: e.exe.parent().map(PathBuf::from),
            size_bytes: None,
            platform: None,
        })
        .collect()
}

/// Reads %APPDATA%\ClawLauncher\manual.json; a missing file means no manual games.
pub struct ManualScanner {
    pub path: PathBuf,
}

impl Scanner for ManualScanner {
    fn source(&self) -> Source {
        Source::Manual
    }
    fn scan(&self) -> Result<Vec<Game>, String> {
        let text = match std::fs::read_to_string(&self.path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
            Err(e) => return Err(format!("manual.json: {e}")),
        };
        let entries: Vec<ManualEntry> = serde_json::from_str(&text).map_err(|e| format!("manual.json: {e}"))?;
        Ok(manual_games(&entries))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_maps_entry() {
        let g = manual_games(&[ManualEntry { title: "Doom".into(), exe: r"D:\Games\Doom\DOOM.exe".into(), args: vec!["-fast".into()] }]);
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].id, r"manual:d:\games\doom\doom.exe");
        assert_eq!(g[0].title, "Doom");
        assert_eq!(g[0].source, Source::Manual);
        assert_eq!(g[0].launch, LaunchTarget::Exe { path: r"D:\Games\Doom\DOOM.exe".into(), args: vec!["-fast".into()] });
        assert_eq!(g[0].install_dir, Some(PathBuf::from(r"D:\Games\Doom")));
    }

    #[test]
    fn manual_missing_file_is_empty() {
        let s = ManualScanner { path: std::env::temp_dir().join("claw-no-such-manual.json") };
        assert_eq!(s.scan(), Ok(vec![]));
    }

    #[test]
    fn manual_corrupt_file_is_error() {
        let p = std::env::temp_dir().join(format!("claw-manual-bad-{}.json", std::process::id()));
        std::fs::write(&p, "[{").unwrap();
        assert!(ManualScanner { path: p }.scan().is_err());
    }
}
