pub mod epic;
pub mod gog;
pub mod manual;
pub mod publisher;
pub mod roms;
pub mod steam;
pub mod ubisoft;

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Steam,
    Ubisoft,
    Manual,
    Emulator,
    Epic,
    Gog,
    Ea,
    Battlenet,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LaunchTarget {
    Url { url: String },
    Exe { path: PathBuf, args: Vec<String> },
    /// ROM started by an emulator from the catalog; the exe is resolved at launch, "{rom}" in args is replaced.
    Emulator { emu: String, rom: PathBuf, args: Vec<String> },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Game {
    /// "<source>:<native id>"
    pub id: String,
    pub title: String,
    pub source: Source,
    pub launch: LaunchTarget,
    pub install_dir: Option<PathBuf>,
    #[serde(default)]
    pub size_bytes: Option<u64>,
    /// System name for ROM games ("PlayStation 2"); None for PC games.
    #[serde(default)]
    pub platform: Option<String>,
}

pub trait Scanner: Send + Sync {
    fn source(&self) -> Source;
    fn scan(&self) -> Result<Vec<Game>, String>;
}

#[derive(Serialize, Clone, Debug)]
pub struct SourceError {
    pub source: Source,
    pub message: String,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct ScanReport {
    pub games: Vec<Game>,
    pub errors: Vec<SourceError>,
}

/// Runs every scanner in its own thread; a failing or panicking scanner only adds an error.
pub fn scan_all(scanners: &[Box<dyn Scanner>]) -> ScanReport {
    let results: Vec<_> = std::thread::scope(|s| {
        let handles: Vec<_> = scanners.iter().map(|sc| (sc.source(), s.spawn(|| sc.scan()))).collect();
        handles.into_iter().map(|(src, h)| (src, h.join())).collect()
    });
    let mut report = ScanReport::default();
    for (source, result) in results {
        match result {
            Ok(Ok(games)) => report.games.extend(games),
            Ok(Err(message)) => report.errors.push(SourceError { source, message }),
            Err(_) => report.errors.push(SourceError { source, message: "Scanner abgestürzt".into() }),
        }
    }
    report.games.sort_by_cached_key(|g| g.title.to_lowercase());
    let mut seen = std::collections::HashSet::new();
    report.games.retain(|g| seen.insert(g.id.clone()));
    report
}

/// Fresh scan results plus the cached games of every source that failed this time,
/// so a transient scanner error never wipes that source from the library.
pub fn merge_with_cache(report: &ScanReport, cached: &[Game]) -> Vec<Game> {
    let failed: Vec<Source> = report.errors.iter().map(|e| e.source).collect();
    let mut games: Vec<Game> = report.games.clone();
    games.extend(cached.iter().filter(|g| failed.contains(&g.source)).cloned());
    games.sort_by_cached_key(|g| g.title.to_lowercase());
    let mut seen = std::collections::HashSet::new();
    games.retain(|g| seen.insert(g.id.clone()));
    games
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake(Source, fn() -> Result<Vec<Game>, String>);
    impl Scanner for Fake {
        fn source(&self) -> Source {
            self.0
        }
        fn scan(&self) -> Result<Vec<Game>, String> {
            (self.1)()
        }
    }

    pub fn game(id: &str, title: &str) -> Game {
        Game {
            id: id.into(),
            title: title.into(),
            source: Source::Manual,
            launch: LaunchTarget::Url { url: "x://".into() },
            install_dir: None,
            size_bytes: None,
            platform: None,
        }
    }

    #[test]
    fn scan_all_isolates_failures() {
        let scanners: Vec<Box<dyn Scanner>> = vec![
            Box::new(Fake(Source::Steam, || Ok(vec![game("s:2", "b"), game("s:1", "A")]))),
            Box::new(Fake(Source::Ubisoft, || Err("kaputt".into()))),
            Box::new(Fake(Source::Manual, || panic!("boom"))),
        ];
        let r = scan_all(&scanners);
        let titles: Vec<_> = r.games.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(titles, ["A", "b"]);
        assert_eq!(r.errors.len(), 2);
        assert!(r.errors.iter().any(|e| e.source == Source::Ubisoft && e.message == "kaputt"));
        assert!(r.errors.iter().any(|e| e.source == Source::Manual && e.message == "Scanner abgestürzt"));
    }

    #[test]
    fn merge_keeps_cached_games_of_failed_sources() {
        let mut steam = game("steam:1", "Cached Steam");
        steam.source = Source::Steam;
        let mut old_ubi = game("ubisoft:9", "Old Ubi");
        old_ubi.source = Source::Ubisoft;
        let mut new_ubi = game("ubisoft:5", "New Ubi");
        new_ubi.source = Source::Ubisoft;
        let report = ScanReport {
            games: vec![new_ubi],
            errors: vec![SourceError { source: Source::Steam, message: "vdf".into() }],
        };
        let merged = merge_with_cache(&report, &[steam, old_ubi]);
        let ids: Vec<_> = merged.iter().map(|g| g.id.as_str()).collect();
        assert_eq!(ids, ["steam:1", "ubisoft:5"]);
    }

    #[test]
    fn scan_all_dedups_by_id() {
        let scanners: Vec<Box<dyn Scanner>> = vec![
            Box::new(Fake(Source::Steam, || Ok(vec![game("s:1", "A")]))),
            Box::new(Fake(Source::Steam, || Ok(vec![game("s:1", "A")]))),
        ];
        assert_eq!(scan_all(&scanners).games.len(), 1);
    }
}
