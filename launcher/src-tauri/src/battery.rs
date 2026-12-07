//! Battery charge limit (ec.rs). The EC only answers admins, so like the fan level it goes through a scheduled
//! task: ClawLauncherBattery runs `claw-launcher.exe --battery-task`, reads battery-request.json from the user's
//! folder and answers in the protected helper folder. It accepts only the steps MSI's own app offers.
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::{Duration, Instant};

pub const TASK: &str = "ClawLauncherBattery";
pub const ARG: &str = "--battery-task";
/// 100 = no limit. Same steps as MSI's "Battery Master".
pub const STEPS: [u8; 3] = [60, 80, 100];

#[derive(Serialize, Deserialize)]
struct Request {
    nonce: u64,
    /// None: only read the current limit.
    set: Option<u8>,
}

#[derive(Serialize, Deserialize)]
struct Answer {
    nonce: u64,
    result: Result<u8, String>,
}

/// One request file: a second request must not overwrite one the task has not read yet.
static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Launcher side: reads (set = None) or sets the limit through the task; the limit now in effect.
pub fn request(set: Option<u8>, requests: &Path, answers: &Path) -> Result<u8, String> {
    if set.is_some_and(|p| !STEPS.contains(&p)) {
        return Err("Diese Ladegrenze wird nicht angeboten".into());
    }
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
    std::fs::write(requests.join("battery-request.json"), serde_json::to_vec(&Request { nonce, set }).map_err(|e| e.to_string())?)
        .map_err(|e| format!("Auftrag nicht geschrieben: {e}"))?;
    use std::os::windows::process::CommandExt;
    let started = std::process::Command::new("schtasks").args(["/Run", "/TN", TASK]).creation_flags(0x0800_0000).output().is_ok_and(|o| o.status.success());
    if !started {
        return Err(format!("Aufgabe {TASK} fehlt: Installer erneut ausführen"));
    }
    let answer = answers.join("battery-answer.json");
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if let Some(a) = std::fs::read(&answer).ok().and_then(|b| serde_json::from_slice::<Answer>(&b).ok()) {
            if a.nonce == nonce {
                return a.result;
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err("Akku-Aufgabe antwortet nicht".into())
}

/// The user's choice: MSI goes back to its own limit when its programs restart (standby, repair, boot).
fn chosen_file(dir: &Path) -> std::path::PathBuf {
    dir.join("battery-limit.txt")
}

fn chosen(dir: &Path) -> Option<u8> {
    std::fs::read_to_string(chosen_file(dir)).ok()?.trim().parse().ok().filter(|p| STEPS.contains(p))
}

/// Settings page: sets the limit and remembers it.
pub fn choose(percent: u8, requests: &Path, answers: &Path) -> Result<u8, String> {
    let now = request(Some(percent), requests, answers)?;
    std::fs::write(chosen_file(requests), percent.to_string()).map_err(|e| format!("Angewendet, aber nicht gespeichert: {e}"))?;
    Ok(now)
}

/// Puts the remembered limit back 20 s from now, once MSI has settled.
pub fn keep() {
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(20));
        let (dir, helper) = (crate::store::data_dir(), crate::store::helper_dir());
        let Some(want) = chosen(&dir) else { return };
        if request(None, &dir, &helper).is_ok_and(|now| now != want) {
            let r = request(Some(want), &dir, &helper);
            crate::msi::log(&format!("battery: limit {want} % again -> {r:?}"));
        }
    });
}

/// Task side (elevated): reads or sets, answers in `answers` (protected helper folder).
pub fn serve(requests: &Path, answers: &Path, read: impl Fn() -> Result<u8, String>, write: impl Fn(u8) -> Result<u8, String>) {
    let Some(req) = std::fs::read(requests.join("battery-request.json")).ok().and_then(|b| serde_json::from_slice::<Request>(&b).ok()) else {
        return;
    };
    let result = match req.set {
        Some(p) if STEPS.contains(&p) => write(p),
        Some(p) => Err(format!("{p} % wird nicht angeboten")),
        None => read(),
    };
    crate::msi::log(&format!("battery task {:?} -> {result:?}", req.set));
    let tmp = answers.join("battery-answer.json.tmp");
    if let Ok(bytes) = serde_json::to_vec(&Answer { nonce: req.nonce, result }) {
        if std::fs::write(&tmp, bytes).is_ok() {
            let _ = std::fs::rename(&tmp, answers.join("battery-answer.json"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembered_limit_must_be_a_step() {
        let d = std::env::temp_dir().join(format!("claw-limit-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for (text, want) in [("80
", Some(80)), ("77", None), ("x", None)] {
            std::fs::write(chosen_file(&d), text).unwrap();
            assert_eq!(chosen(&d), want);
        }
    }

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("claw-bat-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn answer(d: &Path) -> Answer {
        serde_json::from_slice(&std::fs::read(d.join("battery-answer.json")).unwrap()).unwrap()
    }

    #[test]
    fn task_sets_only_offered_steps() {
        let d = dir("steps");
        std::fs::write(d.join("battery-request.json"), r#"{"nonce":3,"set":80}"#).unwrap();
        serve(&d, &d, || Ok(90), |p| Ok(p));
        assert_eq!((answer(&d).nonce, answer(&d).result), (3, Ok(80)));
        std::fs::write(d.join("battery-request.json"), r#"{"nonce":4,"set":20}"#).unwrap();
        serve(&d, &d, || Ok(90), |_| panic!("20 % must not reach the EC"));
        assert!(answer(&d).result.is_err());
        std::fs::write(d.join("battery-request.json"), r#"{"nonce":5,"set":null}"#).unwrap();
        serve(&d, &d, || Ok(90), |_| panic!("read only"));
        assert_eq!(answer(&d).result, Ok(90));
    }

    #[test]
    fn ec_value_decoding() {
        assert_eq!(crate::ec::charge_limit_from(&[1, 0x5A]), Ok(100), "bit 7 clear: limit off (Claw factory state)");
        assert_eq!(crate::ec::charge_limit_from(&[1, 0xD0]), Ok(80));
        assert!(crate::ec::charge_limit_from(&[0, 0x5A]).is_err());
        assert!(crate::ec::charge_limit_from(&[1, 0xFF]).is_err());
    }
}
