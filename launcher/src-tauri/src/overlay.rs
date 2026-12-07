//! Performance overlay: a small transparent window in the top right corner over the game. It never takes
//! focus or clicks (WS_EX_NOACTIVATE, cursor events ignored) and is shown while a game runs and the overlay
//! is switched on (overlay.json, global).
use std::path::Path;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

pub const LABEL: &str = "overlay";
const WIDTH: f64 = 230.0;
const HEIGHT: f64 = 132.0;
const MARGIN: f64 = 16.0;

pub fn enabled(path: &Path) -> bool {
    std::fs::read_to_string(path).is_ok_and(|s| s.trim() == "true")
}

pub fn set_enabled(path: &Path, on: bool) -> std::io::Result<()> {
    std::fs::write(path, if on { "true" } else { "false" })
}

fn ensure_window(app: &AppHandle) -> Option<WebviewWindow> {
    if let Some(w) = app.get_webview_window(LABEL) {
        return Some(w);
    }
    let w = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html".into()))
        .title("Claw Overlay")
        .additional_browser_args(crate::quick::BROWSER_ARGS)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .focused(false)
        .inner_size(WIDTH, HEIGHT)
        .visible(false)
        .build()
        .map_err(|e| crate::msi::log(&format!("overlay window: {e}")))
        .ok()?;
    let _ = w.set_ignore_cursor_events(true);
    no_activate(&w);
    Some(w)
}

/// The overlay must never become the foreground window: the game would lose input focus.
fn no_activate(w: &WebviewWindow) {
    use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::{GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW}};
    // Tauri hands out its own windows-crate HWND; convert by value.
    if let Ok(hwnd) = w.hwnd().map(|h| HWND(h.0 as _)) {
        unsafe {
            let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | (WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0) as isize);
        }
    }
}

/// Top right corner of the primary monitor, shown without activating. Size, position and visibility go
/// straight through Win32 (SetWindowPos/ShowWindow): on the Claw a size set through Tauri before showing
/// did not stick (the window came up huge), and Tauri's hide did not hide a window shown this way.
pub fn show(app: &AppHandle) {
    let Some(w) = ensure_window(app) else { return };
    let Some(m) = w.primary_monitor().ok().flatten() else { return };
    let s = m.scale_factor();
    let (size, pos) = (m.size(), m.position());
    let (width, height) = ((WIDTH * s).round() as i32, (HEIGHT * s).round() as i32);
    let (x, y) = (pos.x + size.width as i32 - width - (MARGIN * s) as i32, pos.y + (MARGIN * s) as i32);
    use windows::Win32::{Foundation::{HWND, RECT}, UI::WindowsAndMessaging::{GetWindowRect, SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_SHOWWINDOW}};
    let Ok(hwnd) = w.hwnd().map(|h| HWND(h.0 as _)) else { return };
    let mut r = RECT::default();
    unsafe {
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, width, height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        let _ = GetWindowRect(hwnd, &mut r);
    }
    crate::msi::log(&format!("overlay: shown at {x},{y} {width}x{height}, window now {}x{}", r.right - r.left, r.bottom - r.top));
}

pub fn hide(app: &AppHandle) {
    use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::{ShowWindow, SW_HIDE}};
    if let Some(hwnd) = app.get_webview_window(LABEL).and_then(|w| w.hwnd().ok()).map(|h| HWND(h.0 as _)) {
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }
}

/// Saved switch (global).
pub fn path() -> std::path::PathBuf {
    crate::store::data_dir().join("overlay.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switch_is_off_until_saved_on() {
        let d = std::env::temp_dir().join(format!("claw-ovl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("overlay.json");
        assert!(!enabled(&p));
        set_enabled(&p, true).unwrap();
        assert!(enabled(&p));
        set_enabled(&p, false).unwrap();
        assert!(!enabled(&p));
    }
}
