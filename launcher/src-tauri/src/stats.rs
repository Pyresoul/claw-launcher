//! Live game stats for the overlay and Auto-TDP. FPS comes from ETW (DXGI Present events) and the CPU
//! temperature from the EC; both need admin rights, so they run in the scheduled task ClawLauncherStats
//! (highest privileges, registered by tasks.rs): `claw-launcher.exe --stats-task`.
//! The launcher starts it with stats-run.json (game folder, its own pid) and stops it by deleting that file;
//! the task writes stats.json once a second and ends when the file is gone or the launcher has exited.
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const TASK: &str = "ClawLauncherStats";
pub const ARG: &str = "--stats-task";
/// Microsoft-Windows-DXGI (D3D10/11/12 and most Vulkan games on Windows). The Present start event is found by
/// its manifest name, not its id: id 42 in older builds, a different id on the Claw's Windows 26300 (2026-12-06).
const DXGI: &str = "CA11C036-0102-4A2D-A6AD-F03CFED5D3C9";

/// Present call start: task "Present" (older builds) or named after the API call, e.g. "IDXGISwapChain_Present" /
/// "IDXGISwapChain1_Present1" (Claw, Windows 26300); opcode Start. Not the multiplane-overlay variant.
pub fn is_present_start(task: &str, opcode: &str) -> bool {
    let task = task.trim();
    let present = task == "Present" || (task.starts_with("IDXGISwapChain") && (task.ends_with("_Present") || task.ends_with("_Present1")));
    present && opcode.trim().trim_start_matches("win:") == "Start"
}
/// Fixed session name: a task that was killed (e.g. by a deploy) leaves its session running; the next one stops it.
const SESSION: &str = "ClawLauncherStats";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Run {
    pub nonce: u64,
    pub dir: PathBuf,
    pub launcher_pid: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Sample {
    pub nonce: u64,
    pub fps: Option<f32>,
    pub frame_ms: Option<f32>,
    pub cpu_temp: Option<u8>,
}

fn run_file(dir: &Path) -> PathBuf {
    dir.join("stats-run.json")
}

fn sample_file(dir: &Path) -> PathBuf {
    dir.join("stats.json")
}

/// FPS and average frame time from present times (oldest first) inside the last `window`.
pub fn fps_from(presents: &[Instant], now: Instant, window: Duration) -> (Option<f32>, Option<f32>) {
    let recent: Vec<&Instant> = presents.iter().filter(|t| now.duration_since(**t) <= window).collect();
    if recent.len() < 2 {
        return (Some(0.0).filter(|_| !presents.is_empty()), None);
    }
    let span = recent[recent.len() - 1].duration_since(*recent[0]).as_secs_f32();
    let frame_ms = span * 1000.0 / (recent.len() - 1) as f32;
    (Some(recent.len() as f32 / window.as_secs_f32()), Some(frame_ms))
}

// ---- launcher side ----

/// Starts measuring for a game folder (no-op if the task is missing; the overlay then shows no FPS).
pub fn start(data: &Path, game_dir: &Path) {
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
    let run = Run { nonce, dir: game_dir.to_path_buf(), launcher_pid: std::process::id() };
    if let Ok(bytes) = serde_json::to_vec(&run) {
        if std::fs::write(run_file(data), bytes).is_ok() {
            use std::os::windows::process::CommandExt;
            let ok = std::process::Command::new("schtasks").args(["/Run", "/TN", TASK]).creation_flags(0x0800_0000).output().is_ok_and(|o| o.status.success());
            crate::msi::log(&format!("stats start {} -> task started {ok}", game_dir.display()));
        }
    }
}

pub fn stop(data: &Path) {
    let _ = std::fs::remove_file(run_file(data));
}

/// The newest sample of the current run, if it is fresh (the task writes one per second).
/// `out`: the protected helper folder the task writes its samples to.
pub fn latest(data: &Path, out: &Path) -> Option<Sample> {
    let run: Run = serde_json::from_slice(&std::fs::read(run_file(data)).ok()?).ok()?;
    let path = sample_file(out);
    let age = std::fs::metadata(&path).and_then(|m| m.modified()).ok()?.elapsed().ok()?;
    let s: Sample = serde_json::from_slice(&std::fs::read(&path).ok()?).ok()?;
    (s.nonce == run.nonce && age < Duration::from_secs(3)).then_some(s)
}

// ---- task side ----

pub fn serve(data: &Path, out: &Path) {
    let Some(run) = std::fs::read(run_file(data)).ok().and_then(|b| serde_json::from_slice::<Run>(&b).ok()) else { return };
    crate::msi::log(&format!("stats task for {}", run.dir.display()));
    let presents: Arc<Mutex<Vec<(u32, Instant)>>> = Arc::default();
    let sink = presents.clone();
    // Present-start decision per event id, from the manifest; for the diagnostics line the names as well.
    let ids: Arc<Mutex<std::collections::BTreeMap<u16, (bool, String, u32)>>> = Arc::default();
    let ids_sink = ids.clone();
    let provider = ferrisetw::provider::Provider::by_guid(DXGI)
        .add_callback(move |record: &ferrisetw::EventRecord, locator: &ferrisetw::schema_locator::SchemaLocator| {
            let present = {
                let mut known = ids_sink.lock().unwrap();
                let e = known.entry(record.event_id()).or_insert_with(|| match locator.event_schema(record) {
                    Ok(s) => (is_present_start(&s.task_name(), &s.opcode_name()), format!("{}/{}", s.task_name().trim(), s.opcode_name().trim()), 0),
                    Err(_) => (false, String::new(), 0),
                });
                e.2 += 1;
                e.0
            };
            if present {
                sink.lock().unwrap().push((record.process_id(), Instant::now()));
            }
        })
        .build();
    let _ = ferrisetw::trace::stop_trace_by_name(SESSION);
    let trace = ferrisetw::trace::UserTrace::new().named(SESSION.to_string()).enable(provider).start_and_process();
    if let Err(e) = &trace {
        crate::msi::log(&format!("stats: ETW start failed: {e:?}"));
    }
    let Ok(mut sys) = sysinfo::System::new() else { return };
    let mut game_pids: Vec<u32> = vec![];
    let mut tick = 0u32;
    loop {
        std::thread::sleep(Duration::from_secs(1));
        let current = std::fs::read(run_file(data)).ok().and_then(|b| serde_json::from_slice::<Run>(&b).ok());
        if current.as_ref() != Some(&run) {
            break;
        }
        use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, UpdateKind};
        if tick % 2 == 0 {
            sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet));
            if sys.process(Pid::from_u32(run.launcher_pid)).is_none() {
                break;
            }
            game_pids = sys.processes().iter().filter(|(_, p)| p.exe().is_some_and(|e| crate::launch::belongs_to(e, &run.dir))).map(|(pid, _)| pid.as_u32()).collect();
        }
        tick += 1;
        let now = Instant::now();
        let times: Vec<Instant> = {
            let mut all = presents.lock().unwrap();
            all.retain(|(_, t)| now.duration_since(*t) < Duration::from_secs(2));
            if tick == 15 {
                // Diagnostics once per run: presents of all processes vs. the game's, and which processes count as the game.
                // DXGI only reports presents of swap chains created while a session listens: a game that was already
                // running before the task started shows none.
                let mut by_pid: Vec<(u32, usize)> = vec![];
                for (pid, _) in all.iter() {
                    match by_pid.iter_mut().find(|(p, _)| p == pid) {
                        Some((_, n)) => *n += 1,
                        None => by_pid.push((*pid, 1)),
                    }
                }
                // Only the events counted as presents; all names are in the manifest if this ever finds none.
                let present: Vec<String> = ids.lock().unwrap().iter().filter(|(_, (p, _, _))| *p).map(|(id, (_, n, c))| format!("{id}={n} x{c}")).collect();
                crate::msi::log(&format!("stats: presents per pid (2 s) {by_pid:?}, game pids {game_pids:?}, present events {present:?}"));
            }
            all.iter().filter(|(pid, _)| game_pids.contains(pid)).map(|(_, t)| *t).collect()
        };
        let (fps, frame_ms) = if trace.is_ok() { fps_from(&times, now, Duration::from_secs(1)) } else { (None, None) };
        let sample = Sample { nonce: run.nonce, fps, frame_ms, cpu_temp: crate::ec::cpu_temp().ok() };
        if let Ok(bytes) = serde_json::to_vec(&sample) {
            let tmp = out.join("stats.json.tmp");
            if std::fs::write(&tmp, bytes).is_ok() {
                let _ = std::fs::rename(&tmp, sample_file(out));
            }
        }
    }
    crate::msi::log("stats task ended");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn present_start_by_name() {
        assert!(is_present_start("Present", "win:Start"));
        assert!(is_present_start("Present ", "Start"));
        assert!(!is_present_start("Present", "win:Stop"));
        assert!(!is_present_start("PresentMultiplaneOverlay", "win:Start"));
        assert!(is_present_start("IDXGISwapChain_Present", "Start"));
        assert!(is_present_start("IDXGISwapChain1_Present1", "Start"));
        assert!(!is_present_start("IDXGISwapChain_Present", "Stop"));
        assert!(!is_present_start("IDXGIOutput_WaitForVBlank", "Start"));
    }

    #[test]
    fn fps_counts_the_last_second() {
        let now = Instant::now();
        let t: Vec<Instant> = (0..90).rev().map(|i| now - Duration::from_micros(i * 16_667)).collect(); // 60 fps for 1.5 s
        let (fps, ms) = fps_from(&t, now, Duration::from_secs(1));
        assert!((fps.unwrap() - 60.0).abs() <= 1.0, "{fps:?}");
        assert!((ms.unwrap() - 16.7).abs() < 0.5, "{ms:?}");
    }

    #[test]
    fn no_presents_means_unknown_and_a_stall_means_zero() {
        let now = Instant::now();
        assert_eq!(fps_from(&[], now, Duration::from_secs(1)), (None, None));
        assert_eq!(fps_from(&[now - Duration::from_millis(1500)], now, Duration::from_secs(1)), (Some(0.0), None));
    }

    #[test]
    fn latest_needs_a_matching_fresh_sample() {
        let d = std::env::temp_dir().join(format!("claw-stats-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        assert_eq!(latest(&d, &d), None);
        std::fs::write(run_file(&d), serde_json::to_vec(&Run { nonce: 5, dir: "C:/g".into(), launcher_pid: 1 }).unwrap()).unwrap();
        std::fs::write(sample_file(&d), r#"{"nonce":4,"fps":60.0,"frame_ms":16.6,"cpu_temp":55}"#).unwrap();
        assert_eq!(latest(&d, &d), None, "sample of an older run");
        std::fs::write(sample_file(&d), r#"{"nonce":5,"fps":60.0,"frame_ms":16.6,"cpu_temp":55}"#).unwrap();
        assert_eq!(latest(&d, &d).unwrap().cpu_temp, Some(55));
        stop(&d);
        assert_eq!(latest(&d, &d), None);
    }
}
