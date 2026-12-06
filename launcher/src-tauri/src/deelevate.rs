//! AnyFSE (and the Claw button's MSI link) start the launcher with admin rights; games and Steam would inherit them.
//! An elevated launcher restarts itself with the desktop shell's (non-admin) token and exits.
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Security::{DuplicateTokenEx, GetTokenInformation, SecurityImpersonation, TokenElevation, TokenPrimary, TOKEN_ALL_ACCESS, TOKEN_DUPLICATE, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::Threading::{
    CreateProcessWithTokenW, GetCurrentProcess, OpenProcess, OpenProcessToken, CREATE_PROCESS_LOGON_FLAGS, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, STARTUPINFOW,
};
use windows::Win32::UI::WindowsAndMessaging::{GetShellWindow, GetWindowThreadProcessId};

/// Command line for the restarted launcher: quoted exe plus the original arguments.
pub fn command_line(exe: &str, args: &[String]) -> String {
    std::iter::once(format!("\"{exe}\"")).chain(args.iter().map(|a| format!("\"{a}\""))).collect::<Vec<_>>().join(" ")
}

pub fn is_elevated() -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut e = TOKEN_ELEVATION::default();
        let mut len = 0u32;
        let ok = GetTokenInformation(token, TokenElevation, Some(&mut e as *mut _ as *mut _), std::mem::size_of::<TOKEN_ELEVATION>() as u32, &mut len).is_ok();
        let _ = CloseHandle(token);
        ok && e.TokenIsElevated != 0
    }
}

/// Starts this exe again with the shell's token. Err leaves the caller running elevated.
fn relaunch_as_shell_user() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let args: Vec<String> = std::env::args().skip(1).collect();
    unsafe {
        // Right after logon AnyFSE can be faster than the desktop shell: wait up to 15 s for it.
        let mut shell = GetShellWindow();
        for _ in 0..30 {
            if !shell.is_invalid() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
            shell = GetShellWindow();
        }
        if shell.is_invalid() {
            return Err("no shell window".into());
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(shell, Some(&mut pid));
        let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).map_err(|e| format!("open shell: {e}"))?;
        let mut shell_token = HANDLE::default();
        let r = OpenProcessToken(proc, TOKEN_DUPLICATE, &mut shell_token);
        let _ = CloseHandle(proc);
        r.map_err(|e| format!("shell token: {e}"))?;
        let mut token = HANDLE::default();
        let r = DuplicateTokenEx(shell_token, TOKEN_ALL_ACCESS, None, SecurityImpersonation, TokenPrimary, &mut token);
        let _ = CloseHandle(shell_token);
        r.map_err(|e| format!("duplicate: {e}"))?;
        let mut cmd: Vec<u16> = command_line(&exe.to_string_lossy(), &args).encode_utf16().chain([0]).collect();
        let si = STARTUPINFOW { cb: std::mem::size_of::<STARTUPINFOW>() as u32, ..Default::default() };
        let mut pi = PROCESS_INFORMATION::default();
        let r = CreateProcessWithTokenW(token, CREATE_PROCESS_LOGON_FLAGS(0), None, Some(PWSTR(cmd.as_mut_ptr())), PROCESS_CREATION_FLAGS(0), None, None, &si, &mut pi);
        let _ = CloseHandle(token);
        r.map_err(|e| format!("create: {e}"))?;
        let _ = CloseHandle(pi.hProcess);
        let _ = CloseHandle(pi.hThread);
    }
    Ok(())
}

/// Call first thing in run(), before the single-instance check: true means a non-admin copy was started, so exit.
pub fn restart_without_admin() -> bool {
    if !is_elevated() {
        return false;
    }
    match relaunch_as_shell_user() {
        Ok(()) => {
            crate::msi::log("deelevate: restarted without admin rights");
            true
        }
        Err(e) => {
            crate::msi::log(&format!("deelevate: staying elevated ({e})"));
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_line_quotes_exe_and_args() {
        assert_eq!(command_line(r"C:\ClawLauncher\claw-launcher.exe", &[]), r#""C:\ClawLauncher\claw-launcher.exe""#);
        assert_eq!(command_line(r"C:\a b\x.exe", &["msi-mcm://open".into()]), r#""C:\a b\x.exe" "msi-mcm://open""#);
    }
}
