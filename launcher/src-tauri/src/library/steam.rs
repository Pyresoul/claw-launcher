use super::{Game, LaunchTarget, Scanner, Source};
use std::path::{Path, PathBuf};

/// Steamworks Common Redistributables: installed everywhere, not a game.
const NOT_GAMES: &[&str] = &["228980"];
/// StateFlags bit 4 = StateFullyInstalled.
const FULLY_INSTALLED: u32 = 4;
const UPDATE_STARTED: u32 = 1024;
const UNINSTALLING: u32 = 2048;

/// Library roots listed in steamapps\libraryfolders.vdf.
/// None if the file cannot be parsed (e.g. Steam is rewriting it right now).
pub fn parse_library_folders(vdf: &str) -> Option<Vec<PathBuf>> {
    let root = keyvalues_parser::parse(vdf).ok()?.into_vdf();
    let obj = root.value.get_obj()?;
    Some(
        obj.values()
            .flatten()
            .filter_map(|lib| str_field(lib.get_obj()?, "path"))
            .map(|p| PathBuf::from(unescape(&p)))
            .collect(),
    )
}

/// One appmanifest_*.acf; None for non-games and apps that are not fully installed.
pub fn parse_app_manifest(acf: &str, library: &Path) -> Option<Game> {
    let parsed = keyvalues_parser::parse(acf).ok()?.into_vdf();
    let obj = parsed.value.get_obj()?;
    let appid = str_field(obj, "appid")?;
    let flags: u32 = str_field(obj, "StateFlags")?.parse().ok()?;
    // An installed game with a started/paused update keeps its old build (buildid != 0) and stays playable via Steam;
    // a first download has buildid 0.
    let updating_installed = flags & UPDATE_STARTED != 0 && str_field(obj, "buildid").is_some_and(|b| b != "0");
    let installed = flags & FULLY_INSTALLED != 0 || updating_installed;
    if NOT_GAMES.contains(&appid.as_str()) || !installed || flags & UNINSTALLING != 0 {
        return None;
    }
    Some(Game {
        id: format!("steam:{appid}"),
        title: str_field(obj, "name")?,
        source: Source::Steam,
        launch: LaunchTarget::Url { url: format!("steam://rungameid/{appid}") },
        install_dir: Some(library.join("steamapps").join("common").join(str_field(obj, "installdir")?)),
        size_bytes: str_field(obj, "SizeOnDisk").and_then(|s| s.parse().ok()),
        platform: None,
    })
}

#[derive(serde::Serialize, Clone, Debug, PartialEq)]
pub struct Download {
    pub id: String,
    pub title: String,
    pub percent: u8,
    pub paused: bool,
}

/// Running or waiting download in an appmanifest.
pub fn parse_download(acf: &str) -> Option<Download> {
    const RUNNING: u32 = 256;
    let parsed = keyvalues_parser::parse(acf).ok()?.into_vdf();
    let obj = parsed.value.get_obj()?;
    let num = |key: &str| str_field(obj, key).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
    let (flags, total, done) = (num("StateFlags") as u32, num("BytesToDownload"), num("BytesDownloaded"));
    let appid = str_field(obj, "appid")?;
    let running = flags & RUNNING != 0;
    // Waiting updates of installed games are no news; an unfinished first install is.
    let first = flags & FULLY_INSTALLED == 0 && flags & UPDATE_STARTED != 0;
    if total == 0 || done >= total || !(running || first) || NOT_GAMES.contains(&appid.as_str()) {
        return None;
    }
    Some(Download { id: format!("steam:{appid}"), title: str_field(obj, "name")?, percent: (done * 100 / total) as u8, paused: !running })
}

pub fn downloads() -> Vec<Download> {
    let Some(vdf) = steam_root().and_then(|r| std::fs::read_to_string(r.join("steamapps").join("libraryfolders.vdf")).ok()) else { return vec![] };
    let files = parse_library_folders(&vdf).unwrap_or_default().into_iter().flat_map(|l| std::fs::read_dir(l.join("steamapps")).into_iter().flatten().flatten());
    files.map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "acf")).filter_map(|p| parse_download(&std::fs::read_to_string(p).ok()?)).collect()
}

fn str_field(obj: &keyvalues_parser::Obj, key: &str) -> Option<String> {
    obj.get(key)?.first()?.get_str().map(str::to_owned)
}

fn unescape(s: &str) -> String {
    s.replace("\\\\", "\\")
}

/// Steam root: HKCU SteamPath, else HKLM InstallPath.
pub(crate) fn steam_root() -> Option<PathBuf> {
    use winreg::{enums::*, RegKey};
    let hkcu = RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Software\Valve\Steam").and_then(|k| k.get_value::<String, _>("SteamPath"));
    let path = hkcu.or_else(|_| {
        RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\WOW6432Node\Valve\Steam").and_then(|k| k.get_value::<String, _>("InstallPath"))
    });
    path.ok().map(PathBuf::from)
}

pub struct SteamScanner;

impl Scanner for SteamScanner {
    fn source(&self) -> Source {
        Source::Steam
    }
    fn scan(&self) -> Result<Vec<Game>, String> {
        let Some(root) = steam_root() else { return Ok(vec![]) };
        let vdf = std::fs::read_to_string(root.join("steamapps").join("libraryfolders.vdf"))
            .map_err(|e| format!("libraryfolders.vdf: {e}"))?;
        let mut games = vec![];
        // A library on a missing drive or removed SD card is skipped, not an error.
        for lib in parse_library_folders(&vdf).ok_or("libraryfolders.vdf nicht lesbar")? {
            let Ok(entries) = std::fs::read_dir(lib.join("steamapps")) else { continue };
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_lowercase();
                if name.starts_with("appmanifest_") && name.ends_with(".acf") {
                    if let Some(g) = std::fs::read_to_string(entry.path()).ok().and_then(|t| parse_app_manifest(&t, &lib)) {
                        games.push(g);
                    }
                }
            }
        }
        Ok(games)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> String {
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/steam").join(name)).unwrap()
    }

    #[test]
    fn library_folders_multiple_drives() {
        let libs = parse_library_folders(&fixture("libraryfolders.vdf")).unwrap();
        assert_eq!(libs, [PathBuf::from(r"C:\Program Files (x86)\Steam"), PathBuf::from(r"D:\SteamLibrary")]);
    }

    #[test]
    fn downloads_from_manifests() {
        let acf = |flags: u32, done: u32| format!("\"AppState\" {{ \"appid\" \"7\" \"name\" \"A\" \"StateFlags\" \"{flags}\" \"BytesToDownload\" \"200\" \"BytesDownloaded\" \"{done}\" }}");
        assert_eq!(parse_download(&acf(1282, 50)), Some(Download { id: "steam:7".into(), title: "A".into(), percent: 25, paused: false }));
        assert!(parse_download(&acf(1026, 0)).unwrap().paused);
        assert_eq!(parse_download(&acf(4, 50)), None, "installed, old numbers");
        assert_eq!(parse_download(&acf(1030, 50)), None, "waiting update");
        assert_eq!(parse_download(&acf(1282, 200)), None);
    }

    #[test]
    fn library_folders_garbage_is_none() {
        assert_eq!(parse_library_folders("\"libraryfolders\" { \"0\" {"), None);
    }

    #[test]
    fn manifest_maps_game() {
        let lib = Path::new(r"C:\Program Files (x86)\Steam");
        let g = parse_app_manifest(&fixture("appmanifest_413150.acf"), lib).unwrap();
        assert_eq!(g.id, "steam:413150");
        assert_eq!(g.title, "Stardew Valley");
        assert_eq!(g.source, Source::Steam);
        assert_eq!(g.launch, LaunchTarget::Url { url: "steam://rungameid/413150".into() });
        assert_eq!(g.install_dir, Some(lib.join("steamapps").join("common").join("Stardew Valley")));
        assert_eq!(g.size_bytes, Some(691846347));
    }

    #[test]
    fn manifest_skips_redistributables() {
        assert_eq!(parse_app_manifest(&fixture("appmanifest_228980.acf"), Path::new("C:\\")), None);
    }

    #[test]
    fn manifest_keeps_game_with_pending_update() {
        // StateFlags 1026 = UpdateRequired + UpdateStarted on an installed game (buildid set).
        let g = parse_app_manifest(&fixture("appmanifest_999001.acf"), Path::new("C:\\")).unwrap();
        assert_eq!(g.id, "steam:999001");
    }

    #[test]
    fn manifest_skips_first_download() {
        let acf = fixture("appmanifest_999001.acf").replace("\"buildid\"\t\t\"16826371\"", "\"buildid\"\t\t\"0\"");
        assert_eq!(parse_app_manifest(&acf, Path::new("C:\\")), None);
    }

    #[test]
    fn manifest_skips_uninstalling() {
        let acf = fixture("appmanifest_413150.acf").replace("\"StateFlags\"\t\t\"4\"", "\"StateFlags\"\t\t\"2052\"");
        assert_eq!(parse_app_manifest(&acf, Path::new("C:\\")), None);
    }

    #[test]
    fn manifest_garbage_is_none() {
        assert_eq!(parse_app_manifest("not a manifest {", Path::new("C:\\")), None);
    }
}
