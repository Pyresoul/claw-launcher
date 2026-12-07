//! Quick menu: a narrow always-on-top side panel (left edge) over the running game to change its performance profile.
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

pub const LABEL: &str = "quick";
/// WebView2 refuses a second window whose arguments differ: same text as additionalBrowserArgs in tauri.conf.json.
/// Tauri's defaults plus sound without a click (the pad is no user gesture).
pub const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --autoplay-policy=no-user-gesture-required";
/// Panel width in logical pixels; height is the full screen.
const WIDTH: f64 = 360.0;

/// When the panel was opened (None = closed).
static OPENED_AT: Mutex<Option<Instant>> = Mutex::new(None);
/// Window that was in front before the panel opened (the game), gets the focus back on close.
static PREVIOUS: Mutex<isize> = Mutex::new(0);

/// Game window the Claw button left for the library.
static GAME: Mutex<isize> = Mutex::new(0);

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum ClawAction {
    ShowLibrary,
    ShowQuick,
    HideQuick,
}

/// What the Claw button / View+Menu does. A panel open for under 1 s stays open (double delivery of one press).
pub fn claw_action(game_running: bool, quick_open_for: Option<Duration>) -> ClawAction {
    match (game_running, quick_open_for) {
        (false, _) => ClawAction::ShowLibrary,
        (true, Some(t)) if t >= Duration::from_secs(1) => ClawAction::HideQuick,
        (true, _) => ClawAction::ShowQuick,
    }
}

/// The MSI link (msi-mcm:) follows the WMI event of the same press, possibly seconds later (elevated start,
/// de-elevated restart, IPC); it only counts as a fallback when WMI saw no press recently.
pub fn protocol_acts(since_wmi_press: Option<Duration>) -> bool {
    since_wmi_press.is_none_or(|t| t >= Duration::from_secs(10))
}

/// MSI link fallback: opens, never closes, so a late duplicate cannot undo the press.
pub fn on_link(app: &AppHandle) {
    if !protocol_acts(crate::button::since_last_press()) {
        return;
    }
    if crate::running_game(app).is_none() || crate::quickkey::enabled() {
        crate::button::bring_to_front(app, "main");
    } else if OPENED_AT.lock().unwrap().is_none() {
        open(app);
    }
}

/// Claw button, View+Menu or the MSI link: quick menu over a running game, otherwise the launcher.
pub fn on_trigger(app: &AppHandle) {
    let open_for = OPENED_AT.lock().unwrap().map(|t| t.elapsed());
    match claw_action(crate::running_game(app).is_some(), open_for) {
        ClawAction::ShowLibrary => {
            close(app, false); // opened without a game by the Quick Settings key
            crate::button::bring_to_front(app, "main")
        }
        ClawAction::ShowQuick => open(app),
        ClawAction::HideQuick => close(app, true),
    }
}

/// Claw button. With the quick menu on the right key, the Claw button switches between game and library instead.
pub fn on_claw(app: &AppHandle) {
    if !(crate::quickkey::enabled() && crate::running_game(app).is_some()) {
        return on_trigger(app);
    }
    if crate::input::foreground_label(app) == Some("main") {
        to_game(app);
    } else {
        to_library(app);
    }
}

/// From the library back to the running game. Without a remembered window, hiding the library lets Windows bring it up.
pub fn to_game(app: &AppHandle) {
    crate::freeze::thaw();
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.hide();
    }
    if crate::overlay::enabled(&crate::overlay::path()) {
        crate::overlay::show(app);
    }
    let game = std::mem::take(&mut *GAME.lock().unwrap());
    if game != 0 {
        crate::button::force_foreground(game);
    }
}

/// From the game or the quick menu to the library; the game freezes if it is allowed to.
pub fn to_library(app: &AppHandle) {
    // With the panel open, the game is the window behind it (0 = opened over the library).
    let behind = *PREVIOUS.lock().unwrap();
    let game = if OPENED_AT.lock().unwrap().is_some() { behind } else { foreground_window() };
    if game != 0 && crate::running_game(app).is_some() {
        *GAME.lock().unwrap() = game;
    }
    close(app, false);
    crate::overlay::hide(app);
    crate::button::bring_to_front(app, "main");
    if let Some(game) = crate::running_game(app).and_then(|id| crate::find_game(app, &id)) {
        crate::freeze::while_in_library(app.clone(), game);
    }
}

/// Quick Settings key: opens and closes the panel, also without a game (brightness, volume, radios).
pub fn toggle(app: &AppHandle) {
    let opened = *OPENED_AT.lock().unwrap();
    match opened {
        None => open(app),
        Some(t) if t.elapsed() >= Duration::from_millis(400) => close(app, true),
        _ => {}
    }
}

fn open(app: &AppHandle) {
    {
        let mut opened = OPENED_AT.lock().unwrap();
        if opened.is_none() {
            *opened = Some(Instant::now());
            // Over our own library (after Y) there is no game window to remember; close() then hides the library.
            let fg = foreground_window();
            *PREVIOUS.lock().unwrap() = if is_ours(app, fg) { 0 } else { fg };
        }
    }
    // The overlay sits on top of everything and would cover the panel.
    crate::overlay::hide(app);
    let Some(w) = ensure_window(app) else {
        *OPENED_AT.lock().unwrap() = None;
        return;
    };
    // Size and position again after show: a size set while hidden did not stick on the Claw (panel was full screen).
    let _ = w.show();
    place(&w);
    let _ = app.emit_to(LABEL, "quick-open", ());
    crate::button::bring_to_front(app, LABEL);
}

/// Hides the panel; `refocus` hands the focus back to the window that was in front before (the game).
pub fn close(app: &AppHandle, refocus: bool) {
    if OPENED_AT.lock().unwrap().take().is_none() {
        return;
    }
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.hide();
    }
    // Only back to the game: after Y (library) the topmost overlay would cover the launcher.
    if refocus && crate::running_game(app).is_some() && crate::overlay::enabled(&crate::overlay::path()) {
        crate::overlay::show(app);
    }
    let previous = std::mem::take(&mut *PREVIOUS.lock().unwrap());
    if !refocus {
        return;
    }
    if previous != 0 {
        crate::button::force_foreground(previous);
    } else if crate::running_game(app).is_none() || crate::quickkey::enabled() {
        // Opened over the library: there the Claw button leads back to the game.
        crate::button::bring_to_front(app, "main");
    } else {
        to_game(app);
    }
}

fn is_ours(app: &AppHandle, hwnd: isize) -> bool {
    ["main", LABEL].into_iter().any(|l| app.get_webview_window(l).and_then(|w| w.hwnd().ok()).is_some_and(|h| h.0 as isize == hwnd))
}

fn foreground_window() -> isize {
    unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() }.0 as isize
}

/// Created on first use (same index.html; +layout.svelte shows the panel for this label), then only shown and hidden.
fn ensure_window(app: &AppHandle) -> Option<WebviewWindow> {
    if let Some(w) = app.get_webview_window(LABEL) {
        return Some(w);
    }
    WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html".into()))
        .title("Claw Schnellmenü")
        .additional_browser_args(BROWSER_ARGS)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .maximizable(false)
        .inner_size(WIDTH, 800.0)
        .position(0.0, 0.0)
        .visible(false)
        .build()
        .map_err(|e| crate::msi::log(&format!("quick window: {e}")))
        .ok()
}

/// Left edge of the monitor the main window is on, full height.
fn place(w: &WebviewWindow) {
    let monitor = w.app_handle().get_webview_window("main").and_then(|m| m.current_monitor().ok().flatten()).or_else(|| w.primary_monitor().ok().flatten());
    let Some(m) = monitor else { return };
    let width = (WIDTH * m.scale_factor()).round() as u32;
    let (size, pos) = (m.size(), m.position());
    let _ = w.set_size(PhysicalSize::new(width, size.height));
    let _ = w.set_position(PhysicalPosition::new(pos.x, pos.y));
    let real = w.outer_size().map(|s| format!("{}x{}", s.width, s.height)).unwrap_or_default();
    crate::msi::log(&format!("quick: placed at {},{} size {width}x{} (scale {}), window now {real}", pos.x, pos.y, size.height, m.scale_factor()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_windows_use_the_same_browser_args() {
        let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(conf["app"]["windows"][0]["additionalBrowserArgs"], BROWSER_ARGS);
    }

    fn s(ms: u64) -> Option<Duration> {
        Some(Duration::from_millis(ms))
    }

    #[test]
    fn no_game_opens_library() {
        assert_eq!(claw_action(false, None), ClawAction::ShowLibrary);
        assert_eq!(claw_action(false, s(5000)), ClawAction::ShowLibrary);
    }

    #[test]
    fn game_running_opens_then_closes_quick() {
        assert_eq!(claw_action(true, None), ClawAction::ShowQuick);
        assert_eq!(claw_action(true, s(300)), ClawAction::ShowQuick);
        assert_eq!(claw_action(true, s(1000)), ClawAction::HideQuick);
    }

    #[test]
    fn protocol_is_fallback_only() {
        assert!(protocol_acts(None));
        assert!(!protocol_acts(s(400)));
        // Elevated start + de-elevated restart + IPC can take several seconds on a busy device.
        assert!(!protocol_acts(s(5000)));
        assert!(!protocol_acts(s(9999)));
        assert!(protocol_acts(s(10_000)));
    }
}
