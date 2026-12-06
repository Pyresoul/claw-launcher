use super::{Game, LaunchTarget, Scanner, Source};
use std::path::{Path, PathBuf};

pub struct System {
    /// Folder under the ROM root, also part of the game id.
    pub dir: &'static str,
    pub name: &'static str,
    /// Emulator id from the emulators catalog.
    pub emu: &'static str,
    pub exts: &'static [&'static str],
    /// Arguments; "{rom}" is replaced by the ROM path at launch.
    pub args: &'static [&'static str],
    /// Emulators used instead of `emu` when installed, first match wins, each with its own arguments.
    pub prefer: &'static [(&'static str, &'static [&'static str])],
}

pub const SYSTEMS: &[System] = &[
    System { dir: "psx", name: "PlayStation", emu: "duckstation", exts: &["cue", "chd", "pbp", "m3u", "iso"], args: &["-batch", "-fullscreen", "--", "{rom}"], prefer: &[] },
    System { dir: "ps2", name: "PlayStation 2", emu: "pcsx2", exts: &["iso", "chd", "cso", "gz"], args: &["-batch", "-fullscreen", "--", "{rom}"], prefer: &[] },
    System { dir: "psp", name: "PSP", emu: "ppsspp", exts: &["iso", "cso", "pbp", "chd"], args: &["--fullscreen", "{rom}"], prefer: &[] },
    System { dir: "gba", name: "Game Boy Advance", emu: "mgba", exts: &["gba"], args: &["-f", "{rom}"], prefer: &[] },
    System { dir: "gb", name: "Game Boy", emu: "mgba", exts: &["gb", "gbc"], args: &["-f", "{rom}"], prefer: &[] },
    System { dir: "nds", name: "Nintendo DS", emu: "melonds", exts: &["nds"], args: &["-f", "{rom}"], prefer: &[] },
    System { dir: "3ds", name: "Nintendo 3DS", emu: "azahar", exts: &["3ds", "cci", "cxi", "3dsx"], args: &["-f", "{rom}"], prefer: &[] },
    System { dir: "dreamcast", name: "Dreamcast", emu: "flycast", exts: &["gdi", "chd", "cdi"], args: &["{rom}"], prefer: &[] },
    System { dir: "xbox", name: "Xbox", emu: "xemu", exts: &["iso"], args: &["-full-screen", "-dvd_path", "{rom}"], prefer: &[] },
    // Keys and firmware come from the user's own Switch (Eden asks for them on first start).
    System { dir: "switch", name: "Nintendo Switch", emu: "eden", exts: &["nsp", "xci"], args: &["-f", "-g", "{rom}"],
        prefer: &[] },
];

/// Emulator and arguments for a system: the first installed `prefer` entry, else the default.
pub fn launcher_for(sys: &System, installed: &dyn Fn(&str) -> bool) -> (&'static str, &'static [&'static str]) {
    sys.prefer.iter().copied().find(|(id, _)| installed(id)).unwrap_or((sys.emu, sys.args))
}

/// "Crash Bandicoot (USA) [!]" -> "Crash Bandicoot".
pub fn clean_title(stem: &str) -> String {
    let mut out = String::with_capacity(stem.len());
    let mut depth = 0;
    for c in stem.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = (depth - 1).max(0),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// "(Disc 2)" … "(Disc 9)" etc.: every disc after the first.
fn is_later_disc(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.match_indices("(disc ").any(|(i, m)| {
        let n: String = lower[i + m.len()..].chars().take_while(|c| c.is_ascii_digit()).collect();
        n.parse::<u32>().is_ok_and(|n| n > 1)
    })
}

/// ROM games of one system folder and its direct subfolders (one game per folder is common for
/// .gdi and multi-bin dumps). Discs listed in an .m3u and discs 2+ are skipped.
pub fn scan_system(dir: &Path, sys: &System) -> Vec<Game> {
    scan_system_with(dir, sys, (sys.emu, sys.args))
}

/// Like scan_system, started with the given emulator and arguments.
pub fn scan_system_with(dir: &Path, sys: &System, launcher: (&str, &[&str])) -> Vec<Game> {
    let Ok(entries) = std::fs::read_dir(dir) else { return vec![] };
    let (dirs, files): (Vec<PathBuf>, Vec<PathBuf>) = entries.flatten().map(|e| e.path()).partition(|p| p.is_dir());
    let mut games = scan_files(&files, sys, None, launcher);
    for sub in dirs {
        let Ok(inner) = std::fs::read_dir(&sub) else { continue };
        let inner: Vec<PathBuf> = inner.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
        let folder = sub.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        games.extend(scan_files(&inner, sys, Some(&folder), launcher));
    }
    games
}

/// `folder`: subfolder name; it becomes the title (dump files are often named generically) and part of the id.
/// Switch updates and DLC are installed into the emulator, not started: "[UPD]"/"[DLC]" tags or a
/// title id in brackets that does not end in 000 (base games end in 000, updates in 800).
fn is_switch_addon(name: &str) -> bool {
    let upper = name.to_uppercase();
    if upper.contains("[UPD]") || upper.contains("[DLC]") {
        return true;
    }
    upper.split('[').filter_map(|s| s.split(']').next()).any(|t| t.len() == 16 && t.starts_with("01") && t.chars().all(|c| c.is_ascii_hexdigit()) && !t.ends_with("000"))
}

fn scan_files(files: &[PathBuf], sys: &System, folder: Option<&str>, (emu, args): (&str, &[&str])) -> Vec<Game> {
    let ext_of = |p: &Path| p.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
    let in_playlist: std::collections::HashSet<String> = files
        .iter()
        .filter(|p| ext_of(p) == "m3u")
        .filter_map(|p| std::fs::read_to_string(p).ok())
        .flat_map(|t| t.lines().map(|l| l.trim().to_lowercase()).collect::<Vec<_>>())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    files
        .iter()
        .filter(|p| sys.exts.contains(&ext_of(p).as_str()))
        .filter_map(|p| {
            let name = p.file_name()?.to_string_lossy().into_owned();
            if ext_of(p) != "m3u" && (in_playlist.contains(&name.to_lowercase()) || is_later_disc(&name)) {
                return None;
            }
            if sys.dir == "switch" && is_switch_addon(&name) {
                return None;
            }
            let rel = match folder {
                Some(f) => format!("{f}/{name}"),
                None => name.clone(),
            };
            let title_src = folder.map(str::to_owned).unwrap_or_else(|| p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default());
            Some(Game {
                id: format!("emulator:{}:{}", sys.dir, rel.to_lowercase()),
                title: clean_title(&title_src),
                source: Source::Emulator,
                launch: LaunchTarget::Emulator { emu: emu.into(), rom: p.clone(), args: args.iter().map(|a| a.to_string()).collect() },
                install_dir: None,
                size_bytes: std::fs::metadata(p).ok().map(|m| m.len()),
                platform: Some(sys.name.to_string()),
            })
        })
        .collect()
}

pub fn system_for(game: &Game) -> Option<&'static System> {
    let dir = game.id.strip_prefix("emulator:")?.split(':').next()?;
    SYSTEMS.iter().find(|s| s.dir == dir)
}

/// Scans `<root>\<system>` folders; creates missing ones so the user sees where ROMs go.
pub struct RomScanner {
    pub root: PathBuf,
}

impl Scanner for RomScanner {
    fn source(&self) -> Source {
        Source::Emulator
    }
    fn scan(&self) -> Result<Vec<Game>, String> {
        let emu_root = crate::emulators::commands::root();
        let installed = |id: &str| crate::emulators::catalog::find(id).and_then(|d| crate::emulators::install::installed_exe(&emu_root, d)).is_some();
        let mut games = vec![];
        for sys in SYSTEMS {
            let dir = self.root.join(sys.dir);
            let _ = std::fs::create_dir_all(&dir);
            games.extend(scan_system_with(&dir, sys, launcher_for(sys, &installed)));
        }
        Ok(games)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("claw-roms-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn sys(dir: &str) -> &'static System {
        SYSTEMS.iter().find(|s| s.dir == dir).unwrap()
    }
    fn titles(games: &[Game]) -> Vec<String> {
        let mut t: Vec<_> = games.iter().map(|g| g.title.clone()).collect();
        t.sort();
        t
    }

    #[test]
    fn launcher_prefers_installed_alternatives() {
        const SYS: System = System { dir: "x", name: "X", emu: "eden", exts: &["nsp"], args: &["-g", "{rom}"], prefer: &[("ryubing", &["--fullscreen", "{rom}"])] };
        assert_eq!(launcher_for(&SYS, &|id| id == "ryubing"), ("ryubing", &["--fullscreen", "{rom}"][..]));
        assert_eq!(launcher_for(&SYS, &|_| false), ("eden", &["-g", "{rom}"][..]));
        let sw = SYSTEMS.iter().find(|s| s.dir == "switch").unwrap();
        assert_eq!(launcher_for(sw, &|_| true).0, "eden");
        let gba = SYSTEMS.iter().find(|s| s.dir == "gba").unwrap();
        assert_eq!(launcher_for(gba, &|_| true).0, "mgba");
    }

    #[test]
    fn switch_updates_and_dlc_are_not_games() {
        assert!(is_switch_addon("DRAGON QUEST MONSTERS The Withered World [01000F1021FB0800][v65536][1.0.1][UPD].nsp"));
        assert!(is_switch_addon("Game [0100ABCD12341001][v0][DLC].nsp"));
        assert!(is_switch_addon("Game [0100ABCD12340800].nsp"));
        assert!(!is_switch_addon("DRAGON QUEST MONSTERS The Withered World [01000F1021FB0000][v0][Base].nsp"));
        assert!(!is_switch_addon("Some Game.xci"));
    }

    #[test]
    fn clean_title_strips_tags() {
        assert_eq!(clean_title("Crash Bandicoot (USA) [!]"), "Crash Bandicoot");
        assert_eq!(clean_title("Pokemon - Emerald Version (Europe) (En,Fr,De)"), "Pokemon - Emerald Version");
        assert_eq!(clean_title("Tetris"), "Tetris");
    }

    #[test]
    fn scan_filters_extensions_and_maps_game() {
        let d = tmp("gba");
        std::fs::write(d.join("Advance Wars (USA).gba"), b"x").unwrap();
        std::fs::write(d.join("readme.txt"), b"x").unwrap();
        std::fs::write(d.join("save.sav"), b"x").unwrap();
        let g = scan_system(&d, sys("gba"));
        assert_eq!(titles(&g), ["Advance Wars"]);
        assert_eq!(g[0].id, "emulator:gba:advance wars (usa).gba");
        assert_eq!(g[0].source, Source::Emulator);
        assert_eq!(
            g[0].launch,
            LaunchTarget::Emulator { emu: "mgba".into(), rom: d.join("Advance Wars (USA).gba"), args: vec!["-f".into(), "{rom}".into()] }
        );
        assert_eq!(system_for(&g[0]).unwrap().name, "Game Boy Advance");
    }

    #[test]
    fn extension_match_ignores_case() {
        let d = tmp("case");
        std::fs::write(d.join("Game.GBA"), b"x").unwrap();
        assert_eq!(scan_system(&d, sys("gba")).len(), 1);
    }

    #[test]
    fn multi_disc_keeps_disc_one() {
        let d = tmp("disc");
        for f in ["FF7 (Disc 1).cue", "FF7 (Disc 1).bin", "FF7 (Disc 2).cue", "FF7 (Disc 3).cue", "Spyro.cue"] {
            std::fs::write(d.join(f), b"x").unwrap();
        }
        assert_eq!(titles(&scan_system(&d, sys("psx"))), ["FF7", "Spyro"]);
    }

    #[test]
    fn m3u_hides_listed_discs() {
        let d = tmp("m3u");
        std::fs::write(d.join("MGS.m3u"), "MGS (Disc 1).chd\r\nMGS (Disc 2).chd\r\n").unwrap();
        std::fs::write(d.join("MGS (Disc 1).chd"), b"x").unwrap();
        std::fs::write(d.join("MGS (Disc 2).chd"), b"x").unwrap();
        let g = scan_system(&d, sys("psx"));
        assert_eq!(g.len(), 1);
        assert!(g[0].id.ends_with("mgs.m3u"));
    }

    #[test]
    fn game_in_subfolder_is_found_with_folder_title() {
        let d = tmp("sub");
        let game = d.join("Sonic Adventure (USA)");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("disc.gdi"), b"x").unwrap();
        std::fs::write(game.join("track01.bin"), b"x").unwrap();
        std::fs::create_dir_all(d.join("deeper").join("more")).unwrap();
        std::fs::write(d.join("deeper").join("more").join("x.gdi"), b"x").unwrap();
        let g = scan_system(&d, sys("dreamcast"));
        assert_eq!(titles(&g), ["Sonic Adventure"]);
        assert_eq!(g[0].id, "emulator:dreamcast:sonic adventure (usa)/disc.gdi");
        assert!(matches!(&g[0].launch, LaunchTarget::Emulator { rom, .. } if rom == &game.join("disc.gdi")));
    }

    #[test]
    fn scanner_creates_system_folders() {
        let root = tmp("root").join("ROMs");
        let games = RomScanner { root: root.clone() }.scan().unwrap();
        assert!(games.is_empty());
        assert!(SYSTEMS.iter().all(|s| root.join(s.dir).is_dir()));
    }
}
