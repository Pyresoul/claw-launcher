//! Self-repair of MSI's command pipe. `\\.\pipe\Command_Center` sometimes stays busy for hours (os error 231):
//! power profiles and Auto-TDP then fail. A restart of the scheduled task \MSI_Center_M_Server followed by the
//! service "MSI Foundation Service" fixes it (docs/hardware.md). That needs admin rights, so
//! the scheduled task ClawLauncherMsiRepair (highest privileges, no arguments to pass) does exactly that.
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const TASK: &str = "ClawLauncherMsiRepair";
pub const ARG: &str = "--msi-repair";
/// At most one repair per this time: a pipe that stays broken must not restart MSI over and over.
const COOLDOWN: Duration = Duration::from_secs(600);

/// Runs after a background repair that worked: re-applies or restores the power state (set in lib.rs).
pub static AFTER: std::sync::OnceLock<Box<dyn Fn() + Send + Sync>> = std::sync::OnceLock::new();

static LAST: Mutex<Option<Instant>> = Mutex::new(None);

pub fn wedged(err: &str) -> bool {
    err.contains("os error 231")
}

pub fn due(last: Option<Instant>, now: Instant) -> bool {
    last.is_none_or(|t| now.duration_since(t) >= COOLDOWN)
}

/// Launcher side: starts the repair (if due) on its own thread and returns at once.
pub fn kick(answers: fn() -> bool) {
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    if !due(*last, now) {
        return;
    }
    *last = Some(now);
    drop(last);
    std::thread::spawn(move || {
        if run(answers) {
            if let Some(after) = AFTER.get() {
                after();
            }
        }
    });
}

/// Settings page button: repairs at once, without the cooldown, and waits for the result. The caller holds
/// power::LOCK, so no power step is cut in half by the MSI restart.
pub fn repair_now(answers: impl Fn() -> bool) -> bool {
    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
    run(answers)
}

/// Written by the task when it is done; new content = this repair has finished.
fn done_file() -> std::path::PathBuf {
    crate::store::helper_dir().join("msi-repair.txt")
}

fn run(answers: impl Fn() -> bool) -> bool {
    if !crate::device::supported() {
        return false;
    }
    let before = std::fs::read(done_file()).ok();
    use std::os::windows::process::CommandExt;
    let started = std::process::Command::new("schtasks").args(["/Run", "/TN", TASK]).creation_flags(0x0800_0000).output().is_ok_and(|o| o.status.success());
    crate::msi::log(&format!("msi repair: pipe busy, repair task started {started}"));
    if !started {
        return false;
    }
    // MSI can answer in the middle of the restart: first wait for the task, then ask.
    let deadline = Instant::now() + Duration::from_secs(90);
    while Instant::now() < deadline && std::fs::read(done_file()).ok() == before {
        std::thread::sleep(Duration::from_millis(500));
    }
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        if answers() {
            crate::msi::log("msi repair: MSI answers again");
            return true;
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    crate::msi::log("msi repair: MSI still not answering");
    false
}

/// Task side (elevated): restarts MSI's server task, then its service. System tools only (see tasks.rs).
pub fn serve() {
    if !crate::device::supported() {
        return;
    }
    let run = |tool: &str, args: &[&str]| crate::tasks::system_tool(tool).args(args).output().is_ok_and(|o| o.status.success());
    let ended = run("schtasks.exe", &["/End", "/TN", "MSI_Center_M_Server"]);
    // It owns the pipe, outlives the server and can hang after standby (Claw, 2026-12-07); the server starts a new one.
    run("taskkill.exe", &["/F", "/IM", "Command Center.exe"]);
    std::thread::sleep(Duration::from_secs(3));
    let started = run("schtasks.exe", &["/Run", "/TN", "MSI_Center_M_Server"]);
    std::thread::sleep(Duration::from_secs(8));
    let stopped = run("net.exe", &["stop", "MSI Foundation Service", "/y"]);
    let service = run("net.exe", &["start", "MSI Foundation Service"]);
    crate::msi::log(&format!("msi repair task: end {ended}, run {started}, stop {stopped}, start {service}"));
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let _ = std::fs::write(done_file(), now.to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_busy_pipe_counts() {
        assert!(wedged("MSI-Dienst nicht erreichbar: Alle Pipeinstanzen sind ausgelastet. (os error 231)"));
        assert!(!wedged("MSI-Dienst antwortet nicht"));
        assert!(!wedged("MSI-Dienst nicht erreichbar: (os error 2)"));
    }

    #[test]
    fn repair_at_most_every_ten_minutes() {
        let now = Instant::now();
        assert!(due(None, now));
        assert!(!due(Some(now - Duration::from_secs(60)), now));
        assert!(due(Some(now - COOLDOWN), now));
    }
}
