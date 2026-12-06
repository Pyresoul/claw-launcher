//! Screenshots and clips through the Windows Game Bar: View+Y / View+X send its shortcuts (Win+Alt+PrtScn,
//! Win+Alt+G = record the last 30 s, needs background recording). The files land in Videos\Captures, which the
//! "Aufnahmen" tab shows.
use serde::Serialize;
use std::path::{Path, PathBuf};

const GAMEDVR: &str = r"Software\Microsoft\Windows\CurrentVersion\GameDVR";

/// Presses Win+Alt+PrtScn (screenshot) or Win+Alt+G (clip of the last 30 s).
pub fn take(clip: bool) {
    use windows::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_LWIN, VK_MENU, VK_SNAPSHOT};
    let key = if clip { VIRTUAL_KEY(0x47) } else { VK_SNAPSHOT }; // 0x47 = G
    let ev = |vk: VIRTUAL_KEY, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, ..Default::default() } },
    };
    let inputs = [ev(VK_LWIN, false), ev(VK_MENU, false), ev(key, false), ev(key, true), ev(VK_MENU, true), ev(VK_LWIN, true)];
    let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
    crate::msi::log(&format!("capture {} -> {sent}/6 keys", if clip { "clip" } else { "screenshot" }));
}

/// Game Bar background recording ("record what happened"); None when Windows has no such setting yet.
pub fn background_recording() -> Option<bool> {
    let key = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey(GAMEDVR).ok()?;
    key.get_value::<u32, _>("HistoricalCaptureEnabled").ok().map(|v| v == 1)
}

/// Settings page switch. Clips need it; it costs a little performance while playing.
pub fn set_background_recording(on: bool) -> std::io::Result<()> {
    let (key, _) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).create_subkey(GAMEDVR)?;
    if on {
        key.set_value("AppCaptureEnabled", &1u32)?;
    }
    key.set_value("HistoricalCaptureEnabled", &u32::from(on))
}

pub fn captures_dir() -> PathBuf {
    dirs::video_dir().unwrap_or_default().join("Captures")
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Capture {
    pub path: String,
    pub name: String,
    pub video: bool,
    /// Unix seconds.
    pub modified: u64,
}

/// Screenshots and clips, newest first, at most `max`.
pub fn list(dir: &Path, max: usize) -> Vec<Capture> {
    let Ok(entries) = std::fs::read_dir(dir) else { return vec![] };
    let mut all: Vec<Capture> = entries
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let ext = path.extension()?.to_string_lossy().to_lowercase();
            let video = match ext.as_str() {
                "png" | "jpg" | "jpeg" => false,
                "mp4" => true,
                _ => return None,
            };
            let modified = e.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
            Some(Capture { name: path.file_stem()?.to_string_lossy().into_owned(), path: path.to_string_lossy().into_owned(), video, modified })
        })
        .collect();
    all.sort_by(|a, b| b.modified.cmp(&a.modified));
    all.truncate(max);
    all
}

/// Opens a capture with its default app; only files inside the captures folder.
pub fn open(path: &str) -> Result<(), String> {
    let p = Path::new(path);
    if p.parent() != Some(captures_dir().as_path()) || !p.is_file() {
        return Err("Keine Aufnahme".into());
    }
    std::process::Command::new("explorer.exe").arg(p).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_images_and_clips_newest_first() {
        let d = std::env::temp_dir().join(format!("claw-cap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        for (name, age) in [("old.png", 300), ("clip.mp4", 100), ("new.jpg", 0), ("notes.txt", 0)] {
            let p = d.join(name);
            std::fs::write(&p, b"x").unwrap();
            let t = std::time::SystemTime::now() - std::time::Duration::from_secs(age);
            std::fs::File::options().write(true).open(&p).unwrap().set_modified(t).unwrap();
        }
        let l = list(&d, 10);
        assert_eq!(l.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["new", "clip", "old"]);
        assert!(l[1].video && !l[0].video);
        assert_eq!(list(&d, 2).len(), 2);
    }

    #[test]
    fn opens_only_captures() {
        assert!(open(r"C:\Windows\System32\calc.exe").is_err());
    }
}
