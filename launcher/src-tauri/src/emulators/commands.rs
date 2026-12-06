//! Tauri commands for the emulators tab.
use super::catalog::find;
use super::install::{install, installed_exe};
use super::service::{download, github_get, latest_releases, read_cache, release_for, statuses, EmuReport, EmuStatus, InstallLocks};
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, Manager};

pub fn root() -> PathBuf {
    dirs::data_local_dir().unwrap_or_else(|| PathBuf::from(".")).join("ClawLauncher").join("emulators")
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Local state only (installed versions + cached latest); no network.
#[tauri::command]
pub async fn list_emulators() -> Vec<EmuStatus> {
    tauri::async_runtime::spawn_blocking(|| statuses(&root(), &read_cache(&root().join("latest.json")))).await.unwrap_or_default()
}

/// Asks GitHub for new versions (cached 6 h).
#[tauri::command]
pub async fn check_emulator_updates() -> EmuReport {
    tauri::async_runtime::spawn_blocking(|| {
        let (latest, error) = latest_releases(&root().join("latest.json"), now(), &github_get);
        EmuReport { emulators: statuses(&root(), &latest), error }
    })
    .await
    .unwrap_or(EmuReport { emulators: vec![], error: Some("Update-Prüfung nicht möglich".into()) })
}

/// Installs or updates one emulator; emits "emu-progress" {id, done, total} at most every 100 ms.
#[tauri::command]
pub async fn install_emulator(app: AppHandle, id: String) -> Result<EmuStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let def = find(&id).ok_or("Unbekannter Emulator")?;
        let locks = app.state::<InstallLocks>();
        let _guard = locks.try_lock(&id).ok_or("läuft bereits")?;
        let cache = root().join("latest.json");
        let release = release_for(&cache, def, &github_get).ok_or("Keine Version gefunden (GitHub nicht erreichbar?)")?;
        let release = &release;
        let mut last = std::time::Instant::now() - std::time::Duration::from_secs(1);
        let mut progress = |done: u64, total: u64| {
            if last.elapsed() >= std::time::Duration::from_millis(100) || done == total {
                last = std::time::Instant::now();
                let _ = app.emit("emu-progress", serde_json::json!({ "id": id, "done": done, "total": total }));
            }
        };
        install(def, release, &root(), &download, &mut progress)?;
        statuses(&root(), &read_cache(&cache)).into_iter().find(|s| s.id == id).ok_or_else(|| "Status fehlt".to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Async + blocking pool: the exe lookup may fall back to scanning a large folder.
#[tauri::command]
pub async fn launch_emulator(app: tauri::AppHandle, id: String) -> Result<(), String> {
    crate::button::unpin(&app);
    tauri::async_runtime::spawn_blocking(move || {
        let def = find(&id).ok_or("Unbekannter Emulator")?;
        let exe = installed_exe(&root(), def).ok_or("Emulator ist nicht installiert")?;
        let mut cmd = std::process::Command::new(&exe);
        if let Some(dir) = exe.parent() {
            cmd.current_dir(dir);
        }
        cmd.spawn().map(|_| ()).map_err(|e| format!("Start fehlgeschlagen: {e}"))
    })
    .await
    .map_err(|e| e.to_string())?
}
