//! Right MSI key ("Quick Settings") for the launcher's quick menu. MSI opens its Game Bar widget on that key only while
//! OSDVer (HKLM, MSI Center M) is 2 or more, and it writes 2 again after every press (tested 2026-12-07). Writing there
//! needs admin rights, so the task ClawLauncherQuickKey holds the value at 1 while the launcher runs and gives it
//! back afterwards. It takes nothing from the launcher but a process id.
use std::path::{Path, PathBuf};
use std::time::Duration;
use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, KEY_SET_VALUE};

pub const TASK: &str = "ClawLauncherQuickKey";
pub const ARG: &str = "--quick-key";
const KEY: &str = r"SOFTWARE\WOW6432Node\MSI\MSI Center M";
const VALUE: &str = "OSDVer";
/// MSI shows its widget from this value on.
const MSI: u32 = 2;
const OURS: u32 = 1;

/// Exists while the key is ours; holds the launcher's process id.
fn file(dir: &Path) -> PathBuf {
    dir.join("quick-key.txt")
}

pub fn enabled() -> bool {
    file(&crate::store::data_path()).exists()
}

/// Settings page switch.
pub fn set_enabled(on: bool) -> std::io::Result<()> {
    let f = file(&crate::store::data_dir());
    if !on {
        return match std::fs::remove_file(f) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()), // the task sees it and gives the key back
        };
    }
    std::fs::write(f, std::process::id().to_string())?;
    run_task();
    Ok(())
}

fn current() -> Option<u32> {
    winreg::RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(KEY).and_then(|k| k.get_value(VALUE)).ok()
}

fn run_task() {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("schtasks").args(["/Run", "/TN", TASK]).creation_flags(0x0800_0000).output();
}

/// Launcher side: starts the task, and again whenever MSI has the key back (task ended, MSI updated).
pub fn spawn() {
    if !crate::device::supported() {
        return;
    }
    std::thread::spawn(|| {
        if enabled() {
            let _ = std::fs::write(file(&crate::store::data_dir()), std::process::id().to_string());
            run_task(); // also when the value is still ours from an earlier run
        }
        loop {
            if enabled() && current().is_some_and(|v| v >= MSI) {
                run_task();
            }
            std::thread::sleep(Duration::from_secs(10));
        }
    });
}

/// Holds the value until `wait` (one pause) reports the end, then puts MSI's value back.
fn hold(wait: impl Fn() -> bool, get: impl Fn() -> Option<u32>, set: impl Fn(u32) -> bool) {
    let mut theirs = MSI;
    loop {
        // A missing value means no MSI Center M (any more): nothing to hold.
        let Some(v) = get() else { return };
        if v >= MSI {
            theirs = v;
            if !set(OURS) {
                return;
            }
        }
        if !wait() {
            set(theirs);
            return;
        }
    }
}

/// Task side (elevated).
pub fn serve(requests: &Path) {
    use windows::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
    use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
    let f = file(requests);
    let Some(pid) = std::fs::read_to_string(&f).ok().and_then(|s| s.trim().parse::<u32>().ok()) else { return };
    if !crate::device::supported() {
        return;
    }
    let Ok(key) = winreg::RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey_with_flags(KEY, KEY_QUERY_VALUE | KEY_SET_VALUE) else { return };
    let Ok(launcher) = (unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }) else { return };
    crate::msi::log("quick key: holding");
    hold(|| unsafe { WaitForSingleObject(launcher, 100) } == WAIT_TIMEOUT && f.exists(), || key.get_value(VALUE).ok(), |v| key.set_value(VALUE, &v).is_ok());
    crate::msi::log("quick key: released");
    let _ = unsafe { CloseHandle(launcher) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[test]
    fn holds_and_gives_back() {
        let (value, round, writes) = (Cell::new(2), Cell::new(0), RefCell::new(vec![]));
        let wait = || {
            round.set(round.get() + 1);
            if round.get() == 2 {
                value.set(3); // MSI writes its own value again
            }
            round.get() < 4
        };
        let set = |v| {
            value.set(v);
            writes.borrow_mut().push(v);
            true
        };
        hold(wait, || Some(value.get()), set);
        assert_eq!(*writes.borrow(), [1, 1, 3]);
    }

    #[test]
    fn stops_without_msi_or_rights() {
        hold(|| panic!("no wait"), || None, |_| panic!("no write"));
        hold(|| panic!("no wait"), || Some(2), |_| false);
    }
}
