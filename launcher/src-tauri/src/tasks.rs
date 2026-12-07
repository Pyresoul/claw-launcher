//! The launcher's elevated helper tasks (fan, stats, battery, MSI repair, Quick Settings key), registered by the launcher itself so the
//! installer, the dev deploy and an elevated start (AnyFSE) all set them up the same way.
//! No PowerShell in anything elevated: it loads modules and profilers named in the user's own environment, so any
//! program of the user could run code as admin that way (review 2026-12-06).

pub const ARG: &str = "--register-tasks";

/// (name, argument, time limit, policy for a second start) of every helper task.
const TASKS: [(&str, &str, &str, &str); 5] = [
    ("ClawLauncherFan", crate::fantask::ARG, "PT1M", "Queue"),
    // A new run must not wait for an old one that is still ending.
    ("ClawLauncherStats", crate::stats::ARG, "PT24H", "Parallel"),
    ("ClawLauncherBattery", crate::battery::ARG, "PT1M", "Queue"),
    ("ClawLauncherMsiRepair", crate::msirepair::ARG, "PT2M", "IgnoreNew"),
    // No time limit: runs as long as the launcher.
    (crate::quickkey::TASK, crate::quickkey::ARG, "PT0S", "IgnoreNew"),
];

/// A System32 program for elevated use: real system folder (not from %SystemRoot%, which the user can override)
/// and no user environment.
pub fn system_tool(name: &str) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    let mut buf = [0u16; 260];
    let len = unsafe { windows::Win32::System::SystemInformation::GetSystemDirectoryW(Some(&mut buf)) } as usize;
    let dir = std::path::PathBuf::from(String::from_utf16_lossy(&buf[..len]));
    let mut c = std::process::Command::new(dir.join(name));
    c.env_clear().env("SystemRoot", dir.parent().unwrap_or(&dir)).current_dir(&dir).creation_flags(0x0800_0000);
    c
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Task definition: started on demand only, as `user` with highest privileges, also on battery.
pub fn xml(user: &str, exe: &str, arg: &str, limit: &str, instances: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
<Principals><Principal id="Author"><UserId>{}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
<Settings><MultipleInstancesPolicy>{instances}</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><ExecutionTimeLimit>{limit}</ExecutionTimeLimit></Settings>
<Actions Context="Author"><Exec><Command>{}</Command><Arguments>{arg}</Arguments></Exec></Actions>
</Task>"#,
        escape(user),
        escape(exe)
    )
}

/// DOMAIN\name of the account this process runs as.
fn account() -> Option<String> {
    use windows::Win32::Security::Authentication::Identity::{GetUserNameExW, NameSamCompatible};
    let mut buf = [0u16; 512];
    let mut len = buf.len() as u32;
    unsafe { GetUserNameExW(NameSamCompatible, Some(windows::core::PWSTR(buf.as_mut_ptr())), &mut len) != 0 }.then(|| String::from_utf16_lossy(&buf[..len as usize]))
}

fn current_exe() -> Option<String> {
    std::env::current_exe().ok().map(|p| p.to_string_lossy().into_owned())
}

/// Only an exe under Program Files may own the elevated tasks: anywhere else a user could swap the file.
pub fn installed(exe: &str, program_files: &str) -> bool {
    let pf = program_files.trim_end_matches('\\').to_lowercase();
    !pf.is_empty() && exe.to_lowercase().starts_with(&(pf + "\\"))
}

/// From HKLM: the environment variable of the same name belongs to the user.
fn program_files() -> String {
    winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\Microsoft\Windows\CurrentVersion")
        .and_then(|k| k.get_value("ProgramFilesDir"))
        .unwrap_or_default()
}

/// Elevated start of the installed launcher: sets up tasks that are missing or point at another exe.
pub fn ensure() {
    if status().iter().any(|(_, ok)| !ok) {
        register_now();
    }
}

/// `--register-tasks` (installer, deploy): registers all tasks fresh; true when every one worked.
/// Copies outside Program Files (dev builds, downloads) leave the tasks alone.
pub fn register_now() -> bool {
    let (Some(exe), Some(user)) = (current_exe(), account()) else { return false };
    if !installed(&exe, &program_files()) {
        crate::msi::log(&format!("tasks: {exe} is not under Program Files, not registered"));
        return false;
    }
    let file = crate::store::helper_dir().join("task.xml");
    let mut all = true;
    for (name, arg, limit, instances) in TASKS {
        let utf16: Vec<u8> = std::iter::once(0xFEFF).chain(xml(&user, &exe, arg, limit, instances).encode_utf16()).flat_map(u16::to_le_bytes).collect();
        let r = std::fs::write(&file, utf16).and_then(|_| system_tool("schtasks.exe").args(["/Create", "/F", "/TN", name, "/XML"]).arg(&file).output());
        let ok = r.as_ref().is_ok_and(|o| o.status.success());
        all &= ok;
        let why = r.map(|o| String::from_utf8_lossy(&o.stderr).trim().to_string()).unwrap_or_else(|e| e.to_string());
        crate::msi::log(&format!("tasks: register {name} -> {ok} {why}"));
    }
    let _ = std::fs::remove_file(&file);
    all
}

/// A task's exported XML points at `exe` with `arg` (case-insensitive path).
pub fn xml_matches(xml: &str, exe: &str, arg: &str) -> bool {
    let between = |tag: &str| xml.split(&format!("<{tag}>")).nth(1).and_then(|s| s.split(&format!("</{tag}>")).next()).map(str::trim);
    between("Command").is_some_and(|c| c.trim_matches('"').eq_ignore_ascii_case(exe)) && between("Arguments").unwrap_or("") == arg
}

/// (task name, set up for this exe) for the settings page.
pub fn status() -> Vec<(String, bool)> {
    let exe = current_exe().unwrap_or_default();
    TASKS
        .iter()
        .map(|(name, arg, ..)| {
            let xml = system_tool("schtasks.exe").args(["/Query", "/TN", name, "/XML"]).output();
            let ok = xml.is_ok_and(|o| o.status.success() && xml_matches(&String::from_utf8_lossy(&o.stdout), &exe, arg));
            (name.to_string(), ok)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn definition_matches_its_exe_and_escapes_names() {
        let exe = r"C:\Program Files\Claw Launcher\claw-launcher.exe";
        let x = xml(r"MSI\A&B", exe, "--fan-task", "PT1M", "Queue");
        assert!(xml_matches(&x, &exe.to_lowercase(), "--fan-task"));
        assert!(!xml_matches(&x, r"C:\ClawLauncher\claw-launcher.exe", "--fan-task"));
        assert!(!xml_matches(&x, exe, "--stats-task"));
        assert!(x.contains(r"<UserId>MSI\A&amp;B</UserId>") && x.contains("HighestAvailable"));
    }

    #[test]
    fn system_tools_run_without_the_user_environment() {
        let out = system_tool("schtasks.exe").args(["/Query", "/TN", "ClawLauncherNoSuchTask"]).output().unwrap();
        assert_eq!(out.status.code(), Some(1), "runs and reports the missing task");
        let set = system_tool("cmd.exe").args(["/d", "/c", "set USERPROFILE"]).output().unwrap();
        assert!(!set.status.success(), "no user variables");
    }

    #[test]
    fn account_has_domain_and_name() {
        assert!(account().unwrap().contains('\\'));
    }

    #[test]
    fn only_program_files_owns_the_tasks() {
        let pf = r"C:\Program Files";
        assert!(installed(r"C:\Program Files\Claw Launcher\claw-launcher.exe", pf));
        assert!(installed(r"c:\program files\claw launcher\claw-launcher.exe", r"C:\Program Files\"));
        assert!(!installed(r"C:\ClawLauncher\claw-launcher.exe", pf));
        assert!(!installed(r"C:\Program Files Evil\claw-launcher.exe", pf));
        assert!(!installed(r"C:\Users\x\Downloads\claw-launcher.exe", ""));
        assert!(!program_files().is_empty());
    }
}
