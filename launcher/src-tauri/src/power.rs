//! Owns the device's ORIGINAL power state across game launches.
//!
//! The original state is read once (before the first profile is applied), persisted to disk before
//! anything is changed, and restored when the last game ends, when a Default-profile game starts,
//! or at the next launcher start after a crash. Restoring is best effort: every step is tried.
use crate::msi::{self, Profile, Send, State};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Modes verified on the device (docs/hardware.md).
pub const KNOWN_MODES: [&str; 3] = ["AIEngine", "Endurance", "Manual"];
/// Plausible PL1 range for values read from MSI (PL2 default is 37 W).
pub const PL1_READ_MIN: u32 = 1;
pub const PL1_READ_MAX: u32 = 37;

/// What has to be restored: the original state and whether a Manual profile touched PL1.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Pending {
    pub mode: String,
    pub pl1_dc: u32,
    pub pl1_ac: u32,
    pub pl1_changed: bool,
}

/// Validates a state read from MSI; refuses anything it could not restore exactly.
pub fn checked(state: &State) -> Result<(String, u32, u32), String> {
    let unclear = || "MSI-Zustand nicht eindeutig lesbar".to_string();
    let mode = state.mode.clone().filter(|m| KNOWN_MODES.contains(&m.as_str())).ok_or_else(unclear)?;
    let ok = |w: Option<u32>| w.filter(|w| (PL1_READ_MIN..=PL1_READ_MAX).contains(w));
    Ok((mode, ok(state.pl1_dc).ok_or_else(unclear)?, ok(state.pl1_ac).ok_or_else(unclear)?))
}

/// Called before a game starts. Applies `profile`, saving the original state first (once).
/// `Profile::Default` restores a pending original instead.
/// Callers hold this around begin/end: both read and write the restore file and the MSI pipe.
pub static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn begin(profile: Profile, send: Send, store: &Path) -> Result<(), String> {
    let existing = pending(store);
    if profile == Profile::Default {
        return match existing {
            Some(_) => end(send, store).map_err(|e| e.join("; ")),
            None => Ok(()),
        };
    }
    // Only the first profiled launch reads the device: later ones would read a profile, not the original.
    let mut p = match existing {
        Some(p) => p,
        None => {
            let (mode, pl1_dc, pl1_ac) = checked(&msi::read_state(send)?)?;
            Pending { mode, pl1_dc, pl1_ac, pl1_changed: false }
        }
    };
    p.pl1_changed |= matches!(profile, Profile::Manual(_));
    save(store, &p)?; // on disk before anything changes, so a crash can still be undone
    if let Err(e) = msi::apply(profile, send) {
        let _ = end(send, store);
        return Err(e);
    }
    Ok(())
}

/// Restores the pending original (best effort) and clears it when every step worked.
/// Returns the errors of the failed steps.
pub fn end(send: Send, store: &Path) -> Result<(), Vec<String>> {
    let Some(p) = pending(store) else { return Ok(()) };
    let mut errors = vec![];
    if p.pl1_changed {
        for (kind, w) in [("dc", p.pl1_dc), ("ac", p.pl1_ac)] {
            if let Err(e) = msi::set_pl1(kind, w, send) {
                errors.push(e);
            }
        }
    }
    if let Err(e) = msi::set_mode(&p.mode, send) {
        errors.push(e);
    }
    if errors.is_empty() {
        let _ = std::fs::remove_file(store);
        Ok(())
    } else {
        Err(errors)
    }
}

pub fn pending(store: &Path) -> Option<Pending> {
    std::fs::read(store).ok().and_then(|b| serde_json::from_slice(&b).ok())
}

fn save(store: &Path, p: &Pending) -> Result<(), String> {
    let tmp = store.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(p).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, store).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("claw-power-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d.join("msi_restore.json")
    }

    /// Fake MSI service with a mutable device state; records every command.
    struct Dev {
        mode: RefCell<&'static str>,
        pl1: RefCell<(u32, u32)>,
        log: RefCell<Vec<String>>,
        pl1_read: &'static str,
        fail_pl1_set: bool,
    }
    impl Dev {
        fn new() -> Self {
            Dev { mode: RefCell::new("AIEngine"), pl1: RefCell::new((17, 17)), log: RefCell::new(vec![]), pl1_read: "", fail_pl1_set: false }
        }
        fn send(&self, cmd: &str) -> Result<String, String> {
            self.log.borrow_mut().push(cmd.to_string());
            let local = |id: &str| match id { "AIEngine" => "KI-Engine", "Endurance" => "Laufzeit", _ => "Manuell" };
            Ok(match cmd {
                "userscenario_get" => local(&self.mode.borrow()).to_string(),
                "userscenario_all_modes_get" => "AIEngine,Endurance,Manual".into(),
                "userscenario_all_modes_name_get" => "KI-Engine,Laufzeit,Manuell".into(),
                "manual_pl1_dc_get" => if self.pl1_read.is_empty() { self.pl1.borrow().0.to_string() } else { self.pl1_read.into() },
                "manual_pl1_ac_get" => if self.pl1_read.is_empty() { self.pl1.borrow().1.to_string() } else { self.pl1_read.into() },
                "userscenario_aiengine_set" => { *self.mode.borrow_mut() = "AIEngine"; String::new() }
                "userscenario_endurance_set" => { *self.mode.borrow_mut() = "Endurance"; String::new() }
                "userscenario_manual_set" => { *self.mode.borrow_mut() = "Manual"; String::new() }
                c if c.starts_with("manual_pl1_") && c.contains("_set:") => {
                    if self.fail_pl1_set { return Ok("False".into()) }
                    let w: u32 = c.rsplit(':').next().unwrap().parse().unwrap();
                    if c.contains("_dc_") { self.pl1.borrow_mut().0 = w } else { self.pl1.borrow_mut().1 = w }
                    "True".into()
                }
                _ => String::new(),
            })
        }
    }

    #[test]
    fn manual_then_end_restores_original() {
        let (dev, store) = (Dev::new(), tmp("basic"));
        begin(Profile::Manual(30), &|c| dev.send(c), &store).unwrap();
        assert_eq!((*dev.mode.borrow(), *dev.pl1.borrow()), ("Manual", (30, 30)));
        assert!(pending(&store).is_some());
        end(&|c| dev.send(c), &store).unwrap();
        assert_eq!((*dev.mode.borrow(), *dev.pl1.borrow()), ("AIEngine", (17, 17)));
        assert!(pending(&store).is_none());
    }

    #[test]
    fn second_launch_keeps_first_original() {
        let (dev, store) = (Dev::new(), tmp("second"));
        begin(Profile::Manual(30), &|c| dev.send(c), &store).unwrap();
        begin(Profile::Endurance, &|c| dev.send(c), &store).unwrap();
        assert_eq!(pending(&store).unwrap().mode, "AIEngine");
        end(&|c| dev.send(c), &store).unwrap();
        assert_eq!((*dev.mode.borrow(), *dev.pl1.borrow()), ("AIEngine", (17, 17)));
    }

    #[test]
    fn default_profile_restores_pending_original() {
        let (dev, store) = (Dev::new(), tmp("default"));
        begin(Profile::Manual(30), &|c| dev.send(c), &store).unwrap();
        begin(Profile::Default, &|c| dev.send(c), &store).unwrap();
        assert_eq!((*dev.mode.borrow(), *dev.pl1.borrow()), ("AIEngine", (17, 17)));
        assert!(pending(&store).is_none());
    }

    #[test]
    fn default_without_pending_sends_nothing() {
        let (dev, store) = (Dev::new(), tmp("noop"));
        begin(Profile::Default, &|c| dev.send(c), &store).unwrap();
        assert!(dev.log.borrow().is_empty());
    }

    #[test]
    fn unknown_mode_refuses_without_change() {
        let (dev, store) = (Dev::new(), tmp("unknown"));
        let send = |c: &str| if c == "userscenario_get" { Ok("Turbo".to_string()) } else { dev.send(c) };
        assert!(begin(Profile::Manual(20), &send, &store).is_err());
        assert!(dev.log.borrow().iter().all(|c| c.ends_with("_get")));
        assert!(pending(&store).is_none());
    }

    #[test]
    fn implausible_pl1_read_refuses() {
        for bad in ["0", "65000", "x"] {
            let (mut dev, store) = (Dev::new(), tmp(&format!("pl1-{bad}")));
            dev.pl1_read = bad;
            assert!(begin(Profile::Manual(20), &|c| dev.send(c), &store).is_err(), "{bad}");
            assert!(dev.log.borrow().iter().all(|c| c.ends_with("_get")));
        }
    }

    #[test]
    fn nul_terminated_replies_are_accepted() {
        let (dev, store) = (Dev::new(), tmp("nul"));
        let send = |c: &str| dev.send(c).map(|r| format!("{r}\0"));
        begin(Profile::Manual(20), &send, &store).unwrap();
        assert_eq!(*dev.pl1.borrow(), (20, 20));
    }

    #[test]
    fn auto_profile_does_not_touch_pl1_on_restore() {
        let (dev, store) = (Dev::new(), tmp("auto"));
        *dev.mode.borrow_mut() = "Manual";
        begin(Profile::Endurance, &|c| dev.send(c), &store).unwrap();
        dev.log.borrow_mut().clear();
        end(&|c| dev.send(c), &store).unwrap();
        assert_eq!(*dev.log.borrow(), ["userscenario_manual_set"]);
    }

    #[test]
    fn restore_is_best_effort_and_keeps_pending_on_error() {
        let (mut dev, store) = (Dev::new(), tmp("besteffort"));
        begin(Profile::Manual(25), &|c| dev.send(c), &store).unwrap();
        dev.fail_pl1_set = true;
        let errs = end(&|c| dev.send(c), &store).unwrap_err();
        assert_eq!(errs.len(), 2);
        assert_eq!(*dev.mode.borrow(), "AIEngine", "mode restored despite PL1 errors");
        assert!(pending(&store).is_some(), "kept for a later retry");
    }

    #[test]
    fn failed_apply_rolls_back() {
        let (mut dev, store) = (Dev::new(), tmp("rollback"));
        dev.fail_pl1_set = true;
        assert!(begin(Profile::Manual(25), &|c| dev.send(c), &store).is_err());
        assert_eq!(*dev.mode.borrow(), "AIEngine");
    }
}
