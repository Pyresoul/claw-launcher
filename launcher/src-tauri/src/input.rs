use serde::Serialize;
use std::time::Duration;

#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum PadEvent {
    Up,
    Down,
    Left,
    Right,
    Confirm,
    Back,
    Details,
    Search,
    PrevSource,
    NextSource,
    Menu,
    QuickMenu,
    /// View + Y: screenshot through the Game Bar.
    Screenshot,
    /// View + X: the last 30 s as a clip (Game Bar background recording).
    Clip,
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct PadSnapshot {
    pub buttons: u16,
    pub lx: i16,
    pub ly: i16,
}

// XInput button masks.
pub const DPAD_UP: u16 = 0x0001;
pub const DPAD_DOWN: u16 = 0x0002;
pub const DPAD_LEFT: u16 = 0x0004;
pub const DPAD_RIGHT: u16 = 0x0008;
pub const START: u16 = 0x0010;
pub const BACK: u16 = 0x0020;
pub const LB: u16 = 0x0100;
pub const RB: u16 = 0x0200;
pub const A: u16 = 0x1000;
pub const B: u16 = 0x2000;
pub const X: u16 = 0x4000;
pub const Y: u16 = 0x8000;

pub const STICK_THRESHOLD: i16 = 16000;
pub const REPEAT_DELAY: Duration = Duration::from_millis(400);
pub const REPEAT_RATE: Duration = Duration::from_millis(120);
pub const COMBO_HOLD: Duration = Duration::from_millis(1000);

/// Buttons of all connected pads OR-ed; stick from the first connected pad.
pub fn combine(pads: &[Option<PadSnapshot>; 4]) -> PadSnapshot {
    let mut out = pads.iter().flatten().next().copied().unwrap_or_default();
    out.buttons = pads.iter().flatten().fold(0, |acc, p| acc | p.buttons);
    out
}

const BUTTONS: [(u16, PadEvent); 7] = [
    (A, PadEvent::Confirm),
    (B, PadEvent::Back),
    (X, PadEvent::Details),
    (Y, PadEvent::Search),
    (LB, PadEvent::PrevSource),
    (RB, PadEvent::NextSource),
    (START, PadEvent::Menu),
];

pub struct PadMapper {
    prev: u16,
    dir: Option<PadEvent>,
    next_repeat: Duration,
    combo_since: Option<Duration>,
    combo_fired: bool,
}

impl PadMapper {
    pub fn new() -> Self {
        Self { prev: 0, dir: None, next_repeat: Duration::ZERO, combo_since: None, combo_fired: false }
    }

    pub fn update(&mut self, s: PadSnapshot, now: Duration) -> Vec<PadEvent> {
        let mut out = vec![];
        let held = |m: u16| s.buttons & m != 0;

        let dir = if held(DPAD_UP) || s.ly > STICK_THRESHOLD {
            Some(PadEvent::Up)
        } else if held(DPAD_DOWN) || s.ly < -STICK_THRESHOLD {
            Some(PadEvent::Down)
        } else if held(DPAD_LEFT) || s.lx < -STICK_THRESHOLD {
            Some(PadEvent::Left)
        } else if held(DPAD_RIGHT) || s.lx > STICK_THRESHOLD {
            Some(PadEvent::Right)
        } else {
            None
        };
        if dir != self.dir {
            self.dir = dir;
            if let Some(d) = dir {
                out.push(d);
                self.next_repeat = now + REPEAT_DELAY;
            }
        } else if let Some(d) = dir {
            if now >= self.next_repeat {
                out.push(d);
                self.next_repeat = now + REPEAT_RATE;
            }
        }

        let pressed = s.buttons & !self.prev;
        for (mask, ev) in BUTTONS {
            // With View held, START belongs to the quick-menu combo and Y/X to the capture combos.
            if pressed & mask != 0 && !(held(BACK) && matches!(mask, START | X | Y)) {
                out.push(ev);
            }
        }

        if held(BACK) && pressed & Y != 0 {
            out.push(PadEvent::Screenshot);
        }
        if held(BACK) && pressed & X != 0 {
            out.push(PadEvent::Clip);
        }
        if held(BACK) && held(START) {
            let since = *self.combo_since.get_or_insert(now);
            if !self.combo_fired && now - since >= COMBO_HOLD {
                out.push(PadEvent::QuickMenu);
                self.combo_fired = true;
            }
        } else {
            self.combo_since = None;
            self.combo_fired = false;
        }

        self.prev = s.buttons;
        out
    }
}

/// Which of our windows ("main" or "quick") is the foreground window (focus may sit in the WebView2 child).
pub(crate) fn foreground_label(app: &tauri::AppHandle) -> Option<&'static str> {
    use tauri::Manager;
    use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, GetForegroundWindow, GA_ROOT};
    let fg = unsafe { GetAncestor(GetForegroundWindow(), GA_ROOT) }.0 as isize;
    ["main", crate::quick::LABEL].into_iter().find(|l| app.get_webview_window(l).and_then(|w| w.hwnd().ok()).is_some_and(|h| h.0 as isize == fg))
}

/// Pad events reach a launcher window only while it is in front; a game in front must not trigger launches.
/// Event name for pad input to the window in front: the hidden main window must not react to quick-menu input.
pub fn pad_event_name(front: Option<&str>) -> Option<&'static str> {
    match front {
        Some("main") => Some("pad"),
        Some("quick") => Some("quick-pad"),
        _ => None,
    }
}

/// Diagnostics: appends focus changes to %LOCALAPPDATA%\ClawLauncher\input.log.
fn log_focus(foreground: bool, tauri_focused: bool) {
    use std::io::Write;
    let dir = dirs::data_local_dir().unwrap_or_default().join("ClawLauncher");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("input.log")) {
        let _ = writeln!(f, "foreground={foreground} tauri_focused={tauri_focused}");
    }
}

/// Vibrates every connected pad for `ms` (strength 0..1).
pub fn rumble(strength: f32, ms: u64) {
    use windows::Win32::UI::Input::XboxController::{XInputSetState, XINPUT_VIBRATION};
    let v = (strength.clamp(0.0, 1.0) * 65535.0) as u16;
    std::thread::spawn(move || {
        let set = |v: u16| (0..4).for_each(|i| _ = unsafe { XInputSetState(i, &XINPUT_VIBRATION { wLeftMotorSpeed: v / 2, wRightMotorSpeed: v }) });
        set(v);
        std::thread::sleep(Duration::from_millis(ms.min(1000)));
        set(0);
    });
}

/// Polls XInput pads 0..3 every 16 ms. Pad events go to the window in front ("pad" main, "quick-pad" quick menu);
/// a game in front gets none. View+Menu (QuickMenu) works always and opens the quick menu or the launcher.
pub fn spawn(app: tauri::AppHandle) {
    use tauri::{Emitter, Manager};
    use windows::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};
    std::thread::spawn(move || {
        let start = std::time::Instant::now();
        let mut mapper = PadMapper::new();
        let mut connected = [true; 4];
        let mut last_probe = Duration::ZERO;
        let mut last_focus: Option<(bool, bool)> = None;
        loop {
            std::thread::sleep(Duration::from_millis(16));
            let now = start.elapsed();
            // shortcut: XInputGetState on an empty slot is slow; re-probe empty slots every 2 s.
            let probe = now - last_probe >= Duration::from_secs(2);
            if probe {
                last_probe = now;
            }
            let mut pads = [None; 4];
            for i in 0..4 {
                if !connected[i] && !probe {
                    continue;
                }
                let mut st = XINPUT_STATE::default();
                connected[i] = unsafe { XInputGetState(i as u32, &mut st) } == 0;
                if connected[i] {
                    let g = st.Gamepad;
                    pads[i] = Some(PadSnapshot { buttons: g.wButtons.0, lx: g.sThumbLX, ly: g.sThumbLY });
                }
            }
            // Tauri's is_focused() stays false while WebView2 (a child window) holds the focus,
            // so the gate asks Windows which top-level window is in front.
            let front = foreground_label(&app);
            let focused = front == Some("main");
            let reported = app.get_webview_window("main").and_then(|w| w.is_focused().ok()).unwrap_or(false);
            if last_focus != Some((focused, reported)) {
                last_focus = Some((focused, reported));
                log_focus(focused, reported);
            }
            for ev in mapper.update(combine(&pads), now) {
                if ev == PadEvent::QuickMenu {
                    // Quick menu over a running game, otherwise back to the launcher (e.g. a game that never started).
                    crate::quick::on_trigger(&app);
                } else if ev == PadEvent::Screenshot || ev == PadEvent::Clip {
                    // Works in every game, like the quick menu.
                    crate::capture::take(ev == PadEvent::Clip);
                } else if let Some(name) = pad_event_name(front) {
                    let _ = app.emit(name, ev);
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }
    fn btn(b: u16) -> PadSnapshot {
        PadSnapshot { buttons: b, ..Default::default() }
    }

    #[test]
    fn press_edge_once() {
        let mut m = PadMapper::new();
        let mut all = vec![];
        for t in [0, 16, 32] {
            all.extend(m.update(btn(A), ms(t)));
        }
        assert_eq!(all, [PadEvent::Confirm]);
    }

    #[test]
    fn direction_repeats() {
        let mut m = PadMapper::new();
        assert_eq!(m.update(btn(DPAD_DOWN), ms(0)), [PadEvent::Down]);
        assert_eq!(m.update(btn(DPAD_DOWN), ms(100)), []);
        assert_eq!(m.update(btn(DPAD_DOWN), ms(400)), [PadEvent::Down]);
        assert_eq!(m.update(btn(DPAD_DOWN), ms(450)), []);
        assert_eq!(m.update(btn(DPAD_DOWN), ms(520)), [PadEvent::Down]);
    }

    #[test]
    fn stick_threshold() {
        let mut m = PadMapper::new();
        assert_eq!(m.update(PadSnapshot { ly: -15000, ..Default::default() }, ms(0)), []);
        let mut m = PadMapper::new();
        assert_eq!(m.update(PadSnapshot { ly: -17000, ..Default::default() }, ms(0)), [PadEvent::Down]);
        let mut m = PadMapper::new();
        assert_eq!(m.update(PadSnapshot { ly: 17000, ..Default::default() }, ms(0)), [PadEvent::Up]);
    }

    #[test]
    fn view_plus_y_and_x_capture_instead_of_search_and_details() {
        let mut m = PadMapper::new();
        assert!(m.update(btn(BACK), ms(0)).is_empty());
        assert_eq!(m.update(btn(BACK | Y), ms(16)), [PadEvent::Screenshot]);
        assert!(m.update(btn(BACK), ms(32)).is_empty());
        assert_eq!(m.update(btn(BACK | X), ms(48)), [PadEvent::Clip]);
        let mut plain = PadMapper::new();
        assert_eq!(plain.update(btn(Y), ms(0)), [PadEvent::Search], "Y alone stays search");
    }

    #[test]
    fn quick_menu_combo() {
        let mut m = PadMapper::new();
        let mut all = vec![];
        let mut t = 0;
        while t <= 1200 {
            all.extend(m.update(btn(BACK | START), ms(t)));
            t += 16;
        }
        assert_eq!(all.iter().filter(|e| **e == PadEvent::QuickMenu).count(), 1);
        assert!(!all.contains(&PadEvent::Menu));
    }

    #[test]
    fn button_mapping() {
        let mut m = PadMapper::new();
        let mut all = vec![];
        for (i, b) in [B, X, Y, LB, RB, START].into_iter().enumerate() {
            all.extend(m.update(btn(b), ms(i as u64 * 100)));
            all.extend(m.update(btn(0), ms(i as u64 * 100 + 50)));
        }
        use PadEvent::*;
        assert_eq!(all, [Back, Details, Search, PrevSource, NextSource, Menu]);
    }

    #[test]
    fn pad_events_go_to_the_window_in_front() {
        assert_eq!(pad_event_name(Some("main")), Some("pad"));
        assert_eq!(pad_event_name(Some("quick")), Some("quick-pad"));
        assert_eq!(pad_event_name(None), None);
    }


    #[test]
    fn combine_any_pad() {
        let c = combine(&[None, None, Some(btn(A)), None]);
        assert_ne!(c.buttons & A, 0);
    }

    #[test]
    fn combine_none_connected() {
        let c = combine(&[None, None, None, None]);
        assert_eq!(c, PadSnapshot::default());
        assert!(PadMapper::new().update(c, ms(0)).is_empty());
    }
}
