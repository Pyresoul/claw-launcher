use crate::library::{Game, LaunchTarget};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq)]
pub enum MonitorState {
    Waiting,
    Running { missing_polls: u8 },
    Ended,
    TimedOut,
}

pub const POLL: Duration = Duration::from_secs(2);
pub const START_TIMEOUT: Duration = Duration::from_secs(60);
/// Self-restarting games (launcher exe -> game exe) leave short gaps without a process.
pub const END_GRACE_POLLS: u8 = 3;

pub fn step(state: &MonitorState, any_running: bool, since_launch: Duration) -> MonitorState {
    use MonitorState::*;
    match (state, any_running) {
        // A late start after the timeout notice is still tracked to its end.
        (Waiting, true) | (Running { .. }, true) | (TimedOut, true) => Running { missing_polls: 0 },
        (Waiting, false) if since_launch >= START_TIMEOUT => TimedOut,
        (Running { missing_polls }, false) if missing_polls + 1 >= END_GRACE_POLLS => Ended,
        (Running { missing_polls }, false) => Running { missing_polls: missing_polls + 1 },
        (s, _) => s.clone(),
    }
}

fn normalize(p: &Path) -> String {
    p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

/// True if `exe` lies inside `install_dir` (case-insensitive, / and \ equal, whole path segments only).
pub fn belongs_to(exe: &Path, install_dir: &Path) -> bool {
    normalize(exe).starts_with(&(normalize(install_dir) + "\\"))
}

/// Folder whose processes count as "the game": the emulator's folder for ROMs, else install_dir,
/// else the exe's parent.
pub fn watch_dir(game: &Game) -> Option<PathBuf> {
    match (&game.install_dir, &game.launch) {
        (_, LaunchTarget::Emulator { emu, .. }) => Some(crate::emulators::commands::root().join(emu)),
        (Some(dir), _) => Some(dir.clone()),
        (None, LaunchTarget::Exe { path, .. }) => path.parent().map(PathBuf::from),
        (None, LaunchTarget::Url { .. }) => None,
    }
}

/// True if any of the given process exes lives in `dir`.
pub fn running_in(exes: &[PathBuf], dir: &Path) -> bool {
    exes.iter().any(|e| belongs_to(e, dir))
}

fn process_exes() -> Vec<PathBuf> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let Ok(mut sys) = System::new() else { return vec![] };
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet));
    sys.processes().values().filter_map(|p| p.exe().map(PathBuf::from)).collect()
}

/// Lower-case names of the exe files directly in `dir` and one folder below. A launcher without admin rights cannot
/// read the path of a game that runs elevated (Diablo II, tested on the Claw 2026-12-06); its name still matches.
pub fn exe_names(dir: &Path) -> std::collections::HashSet<String> {
    let mut names = std::collections::HashSet::new();
    let mut add = |d: &Path, deeper: bool| -> Vec<PathBuf> {
        let mut subdirs = vec![];
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                if deeper {
                    subdirs.push(p);
                }
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe")) {
                let name = e.file_name().to_string_lossy().to_lowercase();
                // Helpers other games bring along too.
                if !["unins", "setup", "crashhandler", "crashreport", "crashpad", "redist", "launcher.exe"].iter().any(|h| name.contains(h)) {
                    names.insert(name);
                }
            }
        }
        subdirs
    };
    for sub in add(dir, true) {
        add(&sub, false);
    }
    names
}

/// Processes whose path is hidden from this launcher, taken before a game starts: they are not that game.
pub fn hidden_pids() -> std::collections::HashSet<sysinfo::Pid> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let Ok(mut sys) = System::new() else { return Default::default() };
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet));
    sys.processes().iter().filter(|(_, p)| p.exe().is_none()).map(|(pid, _)| *pid).collect()
}

/// A process belongs to the game: by its path when readable, else by its exe name.
pub fn is_game_process(exe: Option<&Path>, name: &str, dir: &Path, names: &std::collections::HashSet<String>) -> bool {
    match exe {
        Some(e) => belongs_to(e, dir),
        None => names.contains(&name.to_lowercase()),
    }
}

/// Ends every process whose exe lies in `dir` (the game's watch_dir). Returns (ended, refused);
/// refused are typically elevated processes such as anti-cheat helpers, or the game itself (Diablo II).
pub fn kill_in(dir: &Path) -> (usize, usize) {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let Ok(mut sys) = System::new() else { return (0, 0) };
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet));
    let by_path = sys.processes().values().filter(|p| p.exe().is_some_and(|e| belongs_to(e, dir))).fold((0, 0), |(ok, no), p| if p.kill() { (ok + 1, no) } else { (ok, no + 1) });
    if by_path != (0, 0) {
        return by_path;
    }
    let names = exe_names(dir);
    (0, sys.processes().values().filter(|p| p.exe().is_none() && is_game_process(None, &p.name().to_string_lossy(), dir, &names)).count())
}

/// Emulator arguments with "{rom}" replaced by the ROM path.
pub fn emulator_args(args: &[String], rom: &Path) -> Vec<String> {
    // Passed as separate argv entries, so paths with spaces need no extra quoting.
    args.iter().map(|a| if a == "{rom}" { rom.to_string_lossy().into_owned() } else { a.clone() }).collect()
}

fn spawn_exe(path: &Path, args: &[String]) -> std::io::Result<()> {
    let mut cmd = std::process::Command::new(path);
    cmd.args(args);
    if let Some(dir) = path.parent() {
        cmd.current_dir(dir);
    }
    cmd.spawn().map(|_| ())
}

pub fn start(game: &Game) -> std::io::Result<()> {
    match &game.launch {
        LaunchTarget::Url { url } => std::process::Command::new("explorer.exe").arg(url).spawn().map(|_| ()),
        LaunchTarget::Exe { path, args } => spawn_exe(path, args),
        LaunchTarget::Emulator { emu, rom, args } => {
            let def = crate::emulators::catalog::find(emu).ok_or_else(|| std::io::Error::other("Unbekannter Emulator"))?;
            let exe = crate::emulators::install::installed_exe(&crate::emulators::commands::root(), def).ok_or_else(|| {
                std::io::Error::other(format!("{} ist nicht installiert – im Tab Emulatoren installieren", def.name))
            })?;
            // An instance left open (e.g. BIOS setup) would make the end of this game undetectable.
            if running_in(&process_exes(), &crate::emulators::commands::root().join(emu)) {
                return Err(std::io::Error::other(format!("{} läuft bereits – bitte erst beenden", def.name)));
            }
            spawn_exe(&exe, &emulator_args(args, rom))
        }
    }
}

/// Polls the process list every POLL while `alive()` holds.
/// Calls `on_timeout` once when no game process appeared within START_TIMEOUT (watching continues,
/// so a late start is still tracked) and `on_ended` with the play time (first seen running → ended, without standby).
/// `not_game`: hidden_pids() from before the start.
pub fn watch(
    game: Game,
    not_game: std::collections::HashSet<sysinfo::Pid>,
    alive: impl Fn() -> bool + Send + 'static,
    on_timeout: impl FnOnce() + Send + 'static,
    on_ended: impl FnOnce(Duration) + Send + 'static,
) {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    std::thread::spawn(move || {
        let Some(dir) = watch_dir(&game) else { return on_timeout() };
        let names = exe_names(&dir);
        let Ok(mut sys) = System::new() else { return on_timeout() };
        // The clock runs on in standby, so awake time is summed up per poll.
        let mut last = std::time::Instant::now();
        let (mut awake, mut played) = (Duration::ZERO, Duration::ZERO);
        let kind = ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet);
        let mut state = MonitorState::Waiting;
        let mut on_timeout = Some(on_timeout);
        while alive() {
            std::thread::sleep(POLL);
            sys.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
            let passed = last.elapsed().min(POLL * 5);
            last = std::time::Instant::now();
            awake += passed;
            let any = sys.processes().iter().any(|(pid, p)| (p.exe().is_some() || !not_game.contains(pid)) && is_game_process(p.exe(), &p.name().to_string_lossy(), &dir, &names));
            state = step(&state, any, awake);
            match state {
                MonitorState::TimedOut => {
                    if let Some(f) = on_timeout.take() {
                        f();
                    }
                }
                MonitorState::Running { .. } => played += passed,
                MonitorState::Ended => return on_ended(played),
                _ => {}
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use MonitorState::*;

    const S: Duration = Duration::from_secs(1);

    #[test]
    fn elevated_game_counts_by_name_when_its_path_is_hidden() {
        let dir = std::env::temp_dir().join(format!("claw-exe-names-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        std::fs::write(dir.join("Diablo II.exe"), b"").unwrap();
        std::fs::write(dir.join("bin").join("Game.exe"), b"").unwrap();
        std::fs::write(dir.join("readme.txt"), b"").unwrap();
        let names = exe_names(&dir);
        assert!(is_game_process(None, "Game.exe", &dir, &names), "path hidden (elevated), name matches");
        assert!(is_game_process(None, "diablo ii.exe", &dir, &names));
        assert!(!is_game_process(None, "explorer.exe", &dir, &names));
        assert!(!is_game_process(Some(Path::new(r"C:\Other\Game.exe")), "Game.exe", &dir, &names), "a readable path decides");
        assert!(is_game_process(Some(&dir.join("bin").join("Game.exe")), "Game.exe", &dir, &names));
    }

    #[test]
    fn waiting_to_running() {
        assert_eq!(step(&Waiting, true, 5 * S), Running { missing_polls: 0 });
    }

    #[test]
    fn waiting_times_out() {
        assert_eq!(step(&Waiting, false, 60 * S), TimedOut);
        assert_eq!(step(&Waiting, false, 59 * S), Waiting);
    }

    #[test]
    fn survives_restart_gap() {
        let a = step(&Running { missing_polls: 0 }, false, 70 * S);
        assert_eq!(a, Running { missing_polls: 1 });
        let b = step(&a, false, 72 * S);
        assert_eq!(b, Running { missing_polls: 2 });
        let c = step(&b, true, 74 * S);
        assert_eq!(c, Running { missing_polls: 0 });
    }

    #[test]
    fn timed_out_recovers_when_game_appears() {
        assert_eq!(step(&TimedOut, false, 120 * S), TimedOut);
        assert_eq!(step(&TimedOut, true, 130 * S), Running { missing_polls: 0 });
    }

    #[test]
    fn ends_after_grace() {
        assert_eq!(step(&Running { missing_polls: 2 }, false, 100 * S), Ended);
    }

    #[test]
    fn running_ignores_start_timeout() {
        assert_eq!(step(&Running { missing_polls: 0 }, true, 3600 * S), Running { missing_polls: 0 });
    }

    #[test]
    fn belongs_to_normalizes() {
        assert!(belongs_to(Path::new(r"C:\Games\X\bin\x.exe"), Path::new("c:/games/x/")));
        assert!(!belongs_to(Path::new(r"C:\Games\X2\x.exe"), Path::new(r"C:\Games\X")));
    }

    #[test]
    fn emulator_args_replace_rom() {
        let args = vec!["-batch".to_string(), "--".to_string(), "{rom}".to_string()];
        assert_eq!(emulator_args(&args, Path::new(r"C:\ROMs\ps2\Game (USA).iso")), ["-batch", "--", r"C:\ROMs\ps2\Game (USA).iso"]);
    }

    #[test]
    fn running_in_detects_process_of_folder() {
        let exes = [PathBuf::from(r"C:\Apps\Steam\steam.exe"), PathBuf::from(r"C:\Emu\pcsx2\pcsx2-qt.exe")];
        assert!(running_in(&exes, Path::new(r"c:\emu\pcsx2")));
        assert!(!running_in(&exes, Path::new(r"C:\Emu\duckstation")));
    }

    #[test]
    fn watch_dir_for_rom_is_emulator_folder() {
        let g = Game {
            id: "emulator:gba:x.gba".into(),
            title: "X".into(),
            source: crate::library::Source::Emulator,
            launch: LaunchTarget::Emulator { emu: "mgba".into(), rom: r"C:\ROMs\gba\x.gba".into(), args: vec![] },
            install_dir: None,
            size_bytes: None,
            platform: None,
        };
        assert_eq!(watch_dir(&g), Some(crate::emulators::commands::root().join("mgba")));
    }

    #[test]
    fn watch_dir_falls_back_to_exe_parent() {
        let g = Game {
            id: "manual:x".into(),
            title: "X".into(),
            source: crate::library::Source::Manual,
            launch: LaunchTarget::Exe { path: r"D:\G\x.exe".into(), args: vec![] },
            install_dir: None,
            size_bytes: None,
            platform: None,
        };
        assert_eq!(watch_dir(&g), Some(PathBuf::from(r"D:\G")));
    }
}
