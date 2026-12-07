//! Freezes the running game while the library is in front: its processes are suspended, so it uses no CPU or GPU and
//! waits exactly where it was. Never with anti-cheat; off by default for online games (they would lose the connection)
//! and for games the launcher knows nothing about. Processes of a game that runs as admin cannot be frozen.
use crate::library::{Game, Source};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtSuspendProcess(process: *mut core::ffi::c_void) -> i32;
    fn NtResumeProcess(process: *mut core::ffi::c_void) -> i32;
}

const ANTI_CHEAT: [&str; 9] = ["easyanticheat", "battleye", "anticheat", "anti-cheat", "gameguard", "xigncode", "equ8", "punkbuster", "vanguard"];

/// Process id and start time of everything frozen right now; also on disk, so a crashed launcher can undo it.
static FROZEN: Mutex<Vec<(u32, u64)>> = Mutex::new(Vec::new());

fn choices() -> PathBuf {
    crate::store::data_dir().join("freeze.json")
}

fn state_file() -> PathBuf {
    crate::store::data_dir().join("frozen.json")
}

fn load(path: &Path) -> HashMap<String, bool> {
    std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn has_anti_cheat(dir: &Path) -> bool {
    let hit = |p: &Path| p.file_name().is_some_and(|n| {
        let n = n.to_string_lossy().to_lowercase();
        ANTI_CHEAT.iter().any(|a| n.contains(a))
    });
    let list = |d: &Path| std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    list(dir).iter().any(|p| hit(p) || (p.is_dir() && list(p).iter().any(|q| hit(q))))
}

/// Steam store categories: online play, unless the multiplayer part is only local.
pub fn is_online(categories: &[u64]) -> bool {
    let any = |ids: &[u64]| categories.iter().any(|c| ids.contains(c));
    any(&[20, 27, 36, 38]) || (any(&[1, 9, 49]) && !any(&[24, 37, 39, 47, 48]))
}

/// None = not possible (anti-cheat), else whether this game gets frozen.
pub fn get(game: &Game) -> Option<bool> {
    if game.install_dir.as_deref().is_some_and(has_anti_cheat) {
        return None;
    }
    if let Some(choice) = load(&choices()).get(&game.id) {
        return Some(*choice);
    }
    Some(match game.source {
        Source::Emulator => true,
        // Unknown (offline, not in the store): leave it running.
        Source::Steam => crate::steamstore::item(game.id.trim_start_matches("steam:")).is_some_and(|i| !is_online(&crate::steamstore::player_categories(&i))),
        _ => false,
    })
}

pub fn set(id: &str, on: bool) -> std::io::Result<()> {
    let path = choices();
    let mut all = load(&path);
    all.insert(id.to_string(), on);
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(&all)?)?;
    std::fs::rename(&tmp, path)
}

fn processes() -> Option<System> {
    let mut sys = System::new().ok()?;
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet));
    Some(sys)
}

fn call(pid: u32, f: unsafe extern "system" fn(*mut core::ffi::c_void) -> i32) -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_SUSPEND_RESUME};
    let Ok(h) = (unsafe { OpenProcess(PROCESS_SUSPEND_RESUME, false, pid) }) else { return false };
    let ok = unsafe { f(h.0 as _) } >= 0;
    let _ = unsafe { CloseHandle(h) };
    ok
}

fn suspend(dir: &Path) {
    let Some(sys) = processes() else { return };
    let mut frozen = FROZEN.lock().unwrap_or_else(|e| e.into_inner());
    if !frozen.is_empty() {
        return;
    }
    let me = std::process::id();
    let list: Vec<(u32, u64)> = sys.processes().values().filter(|p| p.pid().as_u32() != me && p.exe().is_some_and(|e| crate::launch::belongs_to(e, dir))).map(|p| (p.pid().as_u32(), p.start_time())).collect();
    // On disk first: a crash in between must not leave a game frozen for good.
    if std::fs::write(state_file(), serde_json::to_vec(&list).unwrap_or_default()).is_err() {
        return;
    }
    *frozen = list.into_iter().filter(|(pid, _)| call(*pid, NtSuspendProcess)).collect();
    crate::msi::log(&format!("freeze: {} processes", frozen.len()));
}

pub fn active() -> bool {
    !FROZEN.lock().unwrap_or_else(|e| e.into_inner()).is_empty()
}

/// Lets the game run again. Cheap when nothing is frozen.
pub fn thaw() {
    let mut frozen = FROZEN.lock().unwrap_or_else(|e| e.into_inner());
    if frozen.is_empty() {
        return;
    }
    let ok = frozen.drain(..).filter(|(pid, _)| call(*pid, NtResumeProcess)).count();
    let _ = std::fs::remove_file(state_file());
    crate::msi::log(&format!("freeze: {ok} processes run again"));
}

/// Launcher start: an earlier run may have ended while a game was frozen.
pub fn recover() {
    let Some(list) = std::fs::read(state_file()).ok().and_then(|b| serde_json::from_slice::<Vec<(u32, u64)>>(&b).ok()) else { return };
    if let Some(sys) = processes() {
        for (pid, start) in list {
            // The same id may belong to another program by now.
            if sys.process(sysinfo::Pid::from_u32(pid)).is_some_and(|p| p.start_time() == start) {
                crate::msi::log(&format!("freeze: recovered {pid} {}", call(pid, NtResumeProcess)));
            }
        }
    }
    let _ = std::fs::remove_file(state_file());
}

/// Freezes the game once the library is really in front, and thaws it as soon as it no longer is.
pub fn while_in_library(app: tauri::AppHandle, game: Game) {
    std::thread::spawn(move || {
        let ours = || matches!(crate::input::foreground_label(&app), Some("main") | Some(crate::quick::LABEL));
        let Some(dir) = crate::launch::watch_dir(&game) else { return };
        if get(&game) != Some(true) {
            return;
        }
        // Full-screen games need a moment to give up the screen.
        std::thread::sleep(Duration::from_millis(1200));
        if !ours() || crate::running_game(&app).as_ref() != Some(&game.id) {
            return;
        }
        suspend(&dir);
        while active() {
            std::thread::sleep(Duration::from_millis(100));
            if !ours() || crate::running_game(&app).as_ref() != Some(&game.id) {
                thaw();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn online_games_by_category() {
        assert!(!is_online(&[2]), "single player");
        assert!(!is_online(&[2, 1, 24, 39]), "couch co-op");
        assert!(is_online(&[2, 1, 38]) && is_online(&[1]) && is_online(&[20]));
    }

    #[test]
    fn anti_cheat_folders() {
        let d = std::env::temp_dir().join(format!("claw-freeze-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("Game").join("Data")).unwrap();
        assert!(!has_anti_cheat(&d));
        std::fs::create_dir_all(d.join("Game").join("EasyAntiCheat")).unwrap();
        assert!(has_anti_cheat(&d));
    }

    #[test]
    fn suspends_and_resumes_a_process() {
        let mut child = std::process::Command::new("ping").args(["-n", "3", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        assert!(call(child.id(), NtSuspendProcess));
        std::thread::sleep(Duration::from_millis(2800));
        assert!(child.try_wait().unwrap().is_none(), "still waiting");
        assert!(call(child.id(), NtResumeProcess));
        assert!(child.wait().unwrap().success());
    }
}
