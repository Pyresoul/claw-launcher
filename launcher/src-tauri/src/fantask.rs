//! WMI allows Set_Fan only to admins, and the launcher runs without admin rights (deelevate.rs). When the
//! direct call is denied, the level goes through the scheduled task ClawLauncherFan (highest privileges,
//! registered by tasks.rs): it runs `claw-launcher.exe --fan-task`, which applies the level from
//! fan-request.json and answers in fan-answer.json. The task accepts nothing but a fan level.
use crate::fan::{self, Level};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::{Duration, Instant};

pub const TASK: &str = "ClawLauncherFan";
pub const ARG: &str = "--fan-task";
const ACCESS_DENIED: &str = "0x80041003";

#[derive(Serialize, Deserialize)]
struct Request {
    nonce: u64,
    level: Level,
}

#[derive(Serialize, Deserialize)]
struct Answer {
    nonce: u64,
    result: Result<(), String>,
}

/// Applies a level (Standard restores the original), through the task when WMI denies the launcher.
/// `store` (original curve) and the task's answer: protected helper folder; the request goes to `requests`.
pub fn apply(level: Level, store: &Path, requests: &Path) -> Result<(), String> {
    match fan::begin(level, &crate::ec::get_curve, &crate::ec::set_curve, store) {
        Err(e) if e.contains(ACCESS_DENIED) => via_task(level, requests, store.parent().unwrap_or(Path::new("."))),
        r => r,
    }
}

fn via_task(level: Level, dir: &Path, answers: &Path) -> Result<(), String> {
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
    let answer = answers.join("fan-answer.json");
    std::fs::write(dir.join("fan-request.json"), serde_json::to_vec(&Request { nonce, level }).map_err(|e| e.to_string())?)
        .map_err(|e| format!("Lüfter-Auftrag nicht geschrieben: {e}"))?;
    if !run_task() {
        return Err(format!("Lüfter-Aufgabe {TASK} fehlt oder startet nicht"));
    }
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        if let Some(a) = std::fs::read(&answer).ok().and_then(|b| serde_json::from_slice::<Answer>(&b).ok()) {
            if a.nonce == nonce {
                return a.result;
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err("Lüfter-Aufgabe antwortet nicht".into())
}

fn run_task() -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    std::process::Command::new("schtasks")
        .args(["/Run", "/TN", TASK])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .is_ok_and(|o| o.status.success())
}

/// Task side: applies the requested level directly and writes the answer.
pub fn serve(requests: &Path, store: &Path, begin: impl Fn(Level) -> Result<(), String>) {
    let dir = store.parent().unwrap_or(Path::new("."));
    let Some(req) = std::fs::read(requests.join("fan-request.json")).ok().and_then(|b| serde_json::from_slice::<Request>(&b).ok()) else {
        return;
    };
    let result = begin(req.level);
    crate::msi::log(&format!("fan task {:?} -> {result:?}", req.level));
    let tmp = dir.join("fan-answer.json.tmp");
    if let Ok(bytes) = serde_json::to_vec(&Answer { nonce: req.nonce, result }) {
        if std::fs::write(&tmp, bytes).is_ok() {
            let _ = std::fs::rename(&tmp, dir.join("fan-answer.json"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serve_answers_the_request_with_its_nonce() {
        let dir = std::env::temp_dir().join(format!("claw-fantask-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("fan-request.json"), r#"{"nonce":7,"level":"cool"}"#).unwrap();
        serve(&dir, &dir.join("fan_restore.json"), |l| if l == Level::Cool { Err("EC".into()) } else { Ok(()) });
        let a: Answer = serde_json::from_slice(&std::fs::read(dir.join("fan-answer.json")).unwrap()).unwrap();
        assert_eq!((a.nonce, a.result), (7, Err("EC".to_string())));
    }

    #[test]
    fn serve_ignores_garbage() {
        let dir = std::env::temp_dir().join(format!("claw-fantask-bad-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("fan-request.json"), r#"{"nonce":7,"level":"max"}"#).unwrap();
        serve(&dir, &dir.join("fan_restore.json"), |_| panic!("must not run"));
        assert!(!dir.join("fan-answer.json").exists());
    }
}
