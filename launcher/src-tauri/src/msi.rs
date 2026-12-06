//! Performance profiles through MSI's own service: text commands on \\.\pipe\Command_Center
//! (the channel MSI Quick Settings uses). See docs/hardware.md.
use serde::{Deserialize, Serialize};

/// Sends one command and returns the reply text.
pub type Send<'a> = &'a dyn Fn(&str) -> Result<String, String>;

pub const MANUAL_STEPS: [u32; 7] = [8, 12, 15, 17, 20, 25, 30];
pub const PL1_MIN: u32 = 8;
pub const PL1_MAX: u32 = 30;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Profile {
    /// Leave MSI's current setting untouched.
    #[default]
    Default,
    Auto,
    Endurance,
    Manual(u32),
}

/// Device state to restore after a game. `mode` is MSI's internal id (AIEngine, Endurance, Manual, …).
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub mode: Option<String>,
    pub pl1_dc: Option<u32>,
    pub pl1_ac: Option<u32>,
}

/// Reply text without surrounding whitespace or NUL terminators.
fn clean(s: &str) -> &str {
    s.trim_matches(|c: char| c.is_whitespace() || c == '\0')
}

pub fn read_state(send: Send) -> Result<State, String> {
    // userscenario_get answers the localized name; map it to the internal id via the two lists
    // (both lists verified on the device: "AIEngine,Endurance,Manual" / "KI-Engine,Laufzeit,Manuell").
    let current = send("userscenario_get")?;
    let ids = send("userscenario_all_modes_get")?;
    let names = send("userscenario_all_modes_name_get")?;
    let ids: Vec<&str> = clean(&ids).split(',').map(clean).collect();
    let names: Vec<&str> = clean(&names).split(',').map(clean).collect();
    let mode = (ids.len() == names.len())
        .then(|| names.iter().position(|n| !n.is_empty() && *n == clean(&current)))
        .flatten()
        .map(|i| ids[i].to_string());
    let num = |cmd: &str| send(cmd).ok().and_then(|r| clean(&r).parse().ok());
    Ok(State { mode, pl1_dc: num("manual_pl1_dc_get"), pl1_ac: num("manual_pl1_ac_get") })
}

/// Only the three modes verified on the device.
pub(crate) fn set_mode(id: &str, send: Send) -> Result<(), String> {
    let cmd = match id {
        "AIEngine" => "userscenario_aiengine_set",
        "Endurance" => "userscenario_endurance_set",
        "Manual" => "userscenario_manual_set",
        other => return Err(format!("Unbekannter MSI-Modus {other}")),
    };
    send(cmd).map(|_| ())
}

pub(crate) fn set_pl1(kind: &str, watts: u32, send: Send) -> Result<(), String> {
    let reply = send(&format!("manual_pl1_{kind}_set:{watts}"))?;
    if clean(&reply) == "True" {
        Ok(())
    } else {
        Err(format!("MSI hat {watts} W nicht übernommen"))
    }
}

pub fn apply(profile: Profile, send: Send) -> Result<(), String> {
    match profile {
        Profile::Default => Ok(()),
        Profile::Auto => set_mode("AIEngine", send),
        Profile::Endurance => set_mode("Endurance", send),
        Profile::Manual(w) => {
            if !(PL1_MIN..=PL1_MAX).contains(&w) {
                return Err(format!("{w} W liegt außerhalb von {PL1_MIN}–{PL1_MAX} W"));
            }
            set_mode("Manual", send)?;
            set_pl1("dc", w, send)?;
            set_pl1("ac", w, send)
        }
    }
}

/// Opens the pipe; retries up to 2 s while all instances are busy (231), between instances (2) or
/// right after the previous connection (5, access denied; seen on the Claw 2026-12-06).
fn open_pipe() -> std::io::Result<std::fs::File> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        match std::fs::OpenOptions::new().read(true).write(true).open(r"\\.\pipe\Command_Center") {
            Err(e) if matches!(e.raw_os_error(), Some(231) | Some(2) | Some(5)) && std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            other => return other,
        }
    }
}

/// Real transport: one pipe connection per command, UTF-8 text both ways, 4 s timeout.
/// An empty reply (server closes) arrives as Ok(0) from read, so every Err here is a real failure.
// shortcut: on timeout the worker thread stays blocked in ReadFile until the server closes; add CancelSynchronousIo if hangs appear.
pub fn pipe_send(cmd: &str) -> Result<String, String> {
    let result = pipe_send_once(cmd);
    // A pipe that stays busy is MSI hanging, not a slow answer: start the repair in the background (msirepair.rs)
    // and report this failure now; callers hold power::LOCK and must not wait the repair out.
    if let Err(e) = &result {
        if crate::msirepair::wedged(e) {
            crate::msirepair::kick(answers);
        }
    }
    result
}

/// True when MSI answers a harmless query (settings page status, repair check).
pub fn answers() -> bool {
    pipe_send_once("userscenario_get").is_ok()
}

fn pipe_send_once(cmd: &str) -> Result<String, String> {
    if !crate::device::supported() {
        return Err(crate::device::ERROR.into());
    }
    use std::io::{Read, Write};
    let cmd_for_log = cmd.to_string();
    let cmd = cmd.to_string();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let result = (|| -> std::io::Result<String> {
            let mut pipe = open_pipe()?;
            pipe.write_all(cmd.as_bytes())?;
            let mut buf = vec![0u8; 8192];
            let n = pipe.read(&mut buf)?;
            Ok(String::from_utf8_lossy(&buf[..n]).into_owned())
        })();
        let _ = tx.send(result);
    });
    let result = match rx.recv_timeout(std::time::Duration::from_secs(4)) {
        Ok(Ok(reply)) => Ok(reply),
        Ok(Err(e)) => Err(format!("MSI-Dienst nicht erreichbar: {e}")),
        Err(_) => Err("MSI-Dienst antwortet nicht".into()),
    };
    log(&format!("{} -> {:?}", cmd_for_log, result));
    result
}

/// Diagnostics for every power step: %LOCALAPPDATA%\ClawLauncher\power.log (capped at ~1 MB). Elevated processes
/// (helper tasks, the elevated start before deelevate) log to helper.log in the protected helper folder instead:
/// an elevated delete/append in a user folder could be redirected to protected files (review 2026-12-06).
pub fn log(line: &str) {
    use std::io::Write;
    static ELEVATED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let path = if *ELEVATED.get_or_init(crate::deelevate::is_elevated) {
        crate::store::helper_dir().join("helper.log")
    } else {
        dirs::data_local_dir().unwrap_or_default().join("ClawLauncher").join("power.log")
    };
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 1 << 20) {
        let _ = std::fs::remove_file(&path);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        let _ = writeln!(f, "{now} {line}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Fake MSI service: answers gets from a table and records every command.
    fn fake(log: &RefCell<Vec<String>>) -> impl Fn(&str) -> Result<String, String> + '_ {
        move |cmd: &str| {
            log.borrow_mut().push(cmd.to_string());
            Ok(match cmd {
                "userscenario_get" => "Manuell",
                "userscenario_all_modes_get" => "AIEngine,Endurance,Manual",
                "userscenario_all_modes_name_get" => "KI-Engine,Laufzeit,Manuell",
                "manual_pl1_dc_get" | "manual_pl1_ac_get" => "17",
                c if c.starts_with("manual_pl1_") && c.contains("_set:") => "True",
                _ => "",
            }
            .to_string())
        }
    }

    #[test]
    fn read_state_maps_localized_mode() {
        let log = RefCell::new(vec![]);
        let s = read_state(&fake(&log)).unwrap();
        assert_eq!(s, State { mode: Some("Manual".into()), pl1_dc: Some(17), pl1_ac: Some(17) });
    }

    #[test]
    fn apply_manual_sets_mode_then_both_pl1() {
        let log = RefCell::new(vec![]);
        apply(Profile::Manual(25), &fake(&log)).unwrap();
        assert_eq!(*log.borrow(), ["userscenario_manual_set", "manual_pl1_dc_set:25", "manual_pl1_ac_set:25"]);
    }

    #[test]
    fn apply_rejects_out_of_range_without_sending() {
        let log = RefCell::new(vec![]);
        assert!(apply(Profile::Manual(45), &fake(&log)).is_err());
        assert!(apply(Profile::Manual(3), &fake(&log)).is_err());
        assert!(log.borrow().is_empty());
    }

    #[test]
    fn apply_modes_and_default() {
        let log = RefCell::new(vec![]);
        apply(Profile::Auto, &fake(&log)).unwrap();
        apply(Profile::Endurance, &fake(&log)).unwrap();
        apply(Profile::Default, &fake(&log)).unwrap();
        assert_eq!(*log.borrow(), ["userscenario_aiengine_set", "userscenario_endurance_set"]);
    }

    #[test]
    fn apply_fails_when_pl1_not_accepted() {
        let refuse = |cmd: &str| -> Result<String, String> { Ok(if cmd.contains("_set:") { "False".into() } else { String::new() }) };
        assert!(apply(Profile::Manual(20), &refuse).is_err());
    }

    /// Real device only (read-only): `<test exe> live_pipe_read --ignored --nocapture` on the Claw.
    #[test]
    #[ignore]
    fn live_pipe_read() {
        for cmd in ["userscenario_get", "userscenario_all_modes_get", "userscenario_all_modes_name_get", "manual_pl1_dc_get", "manual_pl1_ac_get"] {
            println!("{cmd} -> {:?}", pipe_send(cmd));
        }
        println!("read_state -> {:?}", read_state(&pipe_send));
        println!("checked -> {:?}", read_state(&pipe_send).map(|s| crate::power::checked(&s)));
    }

    #[test]
    fn read_state_unmatched_or_mismatched_lists_give_no_mode() {
        let s = read_state(&|c: &str| Ok(if c == "userscenario_get" { "Turbo".into() } else { "A,B".into() })).unwrap();
        assert_eq!(s.mode, None);
        let s = read_state(&|c: &str| {
            Ok(match c {
                "userscenario_get" => "Manuell",
                "userscenario_all_modes_get" => "AIEngine,Manual",
                "userscenario_all_modes_name_get" => "KI-Engine,Laufzeit,Manuell",
                _ => "",
            }
            .into())
        })
        .unwrap();
        assert_eq!(s.mode, None, "list lengths differ");
    }

    #[test]
    fn profile_json_shape() {
        assert_eq!(serde_json::to_string(&Profile::Manual(17)).unwrap(), r#"{"manual":17}"#);
        assert_eq!(serde_json::to_string(&Profile::Auto).unwrap(), r#""auto""#);
    }
}
