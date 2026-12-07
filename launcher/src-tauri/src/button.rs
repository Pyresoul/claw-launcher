//! Claw button (left MSI key): quick menu over a running game, otherwise the launcher (see quick.rs).
//! The button fires MSI_Event in root\WMI; MSIEvt low byte 0x29 = Claw button (measured on the Claw, 2026-12-05).
//! MSI Center M reacts to the same press and opens itself, so we minimize it again and take the foreground.
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};
use wmi::{Variant, WMIConnection};

/// Right MSI key ("Quick Settings").
pub const QUICK_BUTTON: u32 = 0x58;
pub const CLAW_BUTTON: u32 = 0x29;
const MSI_CENTER_EXE: &str = "MSI Center M.exe";

pub fn is_claw_button(evt: u32) -> bool {
    evt & 0xFF == CLAW_BUTTON
}

fn as_u32(v: &Variant) -> Option<u32> {
    match v {
        Variant::UI4(n) => Some(*n),
        Variant::I4(n) => Some(*n as u32),
        _ => None,
    }
}

/// Listens for the Claw button for the whole app lifetime; reconnects after WMI errors.
pub fn spawn(app: AppHandle) {
    std::thread::spawn(move || loop {
        if let Err(e) = listen(&app) {
            crate::msi::log(&format!("button: {e}"));
        }
        std::thread::sleep(Duration::from_secs(10));
    });
}

fn listen(app: &AppHandle) -> Result<(), String> {
    let con = WMIConnection::with_namespace_path("ROOT\\WMI").map_err(|e| e.to_string())?;
    let events = con.raw_notification::<HashMap<String, Variant>>("SELECT * FROM MSI_Event").map_err(|e| e.to_string())?;
    crate::msi::log("button: listening");
    for ev in events {
        let ev = ev.map_err(|e| e.to_string())?;
        let Some(evt) = ev.get("MSIEvt").and_then(as_u32) else { continue };
        if evt & 0xFF == QUICK_BUTTON {
            let free = crate::quickkey::enabled() && crate::device::supported();
            crate::msi::log(&format!("button: quick settings pressed, ours {free}"));
            if free {
                crate::quick::toggle(app);
            }
        } else if !is_claw_button(evt) {
            crate::msi::log(&format!("button: event {evt:#x}"));
        } else {
            *LAST_PRESS.lock().unwrap() = Some(Instant::now());
            crate::msi::log("button: claw pressed");
            crate::quick::on_claw(app);
        }
    }
    Err("event stream ended".into())
}

/// A newer bring_to_front call ends the loop of an older one.
static GEN: AtomicU64 = AtomicU64::new(0);
static LAST_PRESS: Mutex<Option<Instant>> = Mutex::new(None);

/// Time since the last Claw button press seen over WMI.
pub fn since_last_press() -> Option<Duration> {
    LAST_PRESS.lock().unwrap().map(|t| t.elapsed())
}

/// Shows window `label` and keeps it in front for 3 s or until it is hidden (MSI Center M, if still installed,
/// opens with a delay). MSI Center M runs elevated, so we cannot minimize or close it; we pin the main window on top instead.
pub fn bring_to_front(app: &AppHandle, label: &'static str) {
    let my = GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    std::thread::spawn(move || {
        let Some(win) = app.get_webview_window(label) else { return };
        let _ = win.show();
        let mut pinned = false;
        let mut logged = false;
        for _ in 0..30 {
            let (n, _) = msi_center_windows();
            if GEN.load(Ordering::SeqCst) != my || !win.is_visible().unwrap_or(false) {
                break;
            }
            if label == "main" && n > 0 && !pinned {
                pinned = win.set_always_on_top(true).is_ok();
            }
            if crate::input::foreground_label(&app) != Some(label) {
                if let Ok(h) = win.hwnd() {
                    let r = force_foreground(h.0 as isize);
                    if !logged {
                        logged = true;
                        crate::msi::log(&format!("button: force_foreground {label} {r}"));
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        // Above a non-topmost MSI Center M we stay on top without the pin; a topmost one keeps the pin until the next launch.
        if pinned && !msi_center_windows().1 {
            unpin(&app);
        }
    });
}

/// Visible, non-minimized MSI Center M windows: (count, any of them topmost).
fn msi_center_windows() -> (u32, bool) {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, GetWindowLongW, IsIconic, IsWindowVisible, GWL_EXSTYLE, WS_EX_TOPMOST};

    let Ok(mut sys) = System::new() else { return (0, false) };
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let pids: Vec<u32> = sys.processes_by_exact_name(MSI_CENTER_EXE.as_ref()).map(|p| p.pid().as_u32()).collect();
    if pids.is_empty() {
        return (0, false);
    }
    let mut state = (pids, 0u32, false);
    unsafe extern "system" fn each(hwnd: HWND, lp: LPARAM) -> BOOL {
        let (pids, n, top) = unsafe { &mut *(lp.0 as *mut (Vec<u32>, u32, bool)) };
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        if pids.contains(&pid) && unsafe { IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool() } {
            *n += 1;
            *top |= unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST.0 != 0;
        }
        true.into()
    }
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut state as *mut (Vec<u32>, u32, bool) as isize)) };
    (state.1, state.2)
}

/// Drops the always-on-top pin set by the Claw button (before a game or emulator starts).
// shortcut: switching apps with Alt+Tab while pinned leaves the launcher on top; unpin on focus loss if that bothers.
pub fn unpin(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_always_on_top(false);
    }
}

/// A background process may not take the foreground; attaching to the foreground thread's input lifts that.
pub fn force_foreground(hwnd: isize) -> String {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows::Win32::UI::WindowsAndMessaging::{BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE};
    let hwnd = HWND(hwnd as *mut core::ffi::c_void);
    unsafe {
        let fg_thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let me = GetCurrentThreadId();
        let attached = fg_thread != 0 && fg_thread != me && AttachThreadInput(me, fg_thread, true).as_bool();
        // Only minimized windows: SW_RESTORE would show a hidden window again and un-maximize a game.
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let _ = BringWindowToTop(hwnd);
        let ok = SetForegroundWindow(hwnd).as_bool();
        let err = windows::Win32::Foundation::GetLastError().0;
        if attached {
            let _ = AttachThreadInput(me, fg_thread, false);
        }
        format!("attached={attached} set_foreground={ok} last_error={err}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claw_button_matches_low_byte_only() {
        assert!(is_claw_button(0x220029));
        assert!(is_claw_button(0x29));
        assert!(!is_claw_button(0x220058));
        assert!(!is_claw_button(0x2900));
    }

    #[test]
    fn msievt_variant_types() {
        assert_eq!(as_u32(&Variant::UI4(0x220029)), Some(0x220029));
        assert_eq!(as_u32(&Variant::I4(0x220029)), Some(0x220029));
        assert_eq!(as_u32(&Variant::String("x".into())), None);
    }
}
