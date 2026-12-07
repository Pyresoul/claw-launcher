pub mod achievements;
pub mod artwork;
pub mod autotdp;
pub mod battery;
pub mod capture;
pub mod autostart;
pub mod button;
pub mod community;
pub mod covers;
pub mod deelevate;
pub mod device;
pub mod ec;
pub mod emulators;
pub mod fan;
pub mod fantask;
pub mod fps;
pub mod freeze;
pub mod goal;
pub mod hz;
pub mod system;
pub mod tasks;
pub mod update;
pub mod stats;
pub mod igcl;
pub mod input;
pub mod launch;
pub mod light;
pub mod marks;
pub mod playtime;
pub mod power;
pub mod profiles;
pub mod quick;
pub mod quickkey;
pub mod report;
pub mod resume;
pub mod saves;
pub mod retro;
pub mod retroart;
pub mod sgdb;
pub mod library;
pub mod meta;
pub mod msi;
pub mod msirepair;
pub mod overlay;
pub mod steamstore;
pub mod store;

use library::{manual::ManualScanner, scan_all, steam::SteamScanner, ubisoft::UbisoftScanner, Game, ScanReport, Scanner};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};

struct AppState {
    games: Mutex<Vec<Game>>,
    launch_gen: Arc<AtomicU64>,
    /// Serializes launches: overlapping profile changes would capture each other as "original".
    launching: std::sync::atomic::AtomicBool,
    /// Game started from the launcher whose end we can detect; the quick menu acts on it.
    running: Mutex<Option<String>>,
    /// Steam games that are not installed (steam_owned).
    owned: Mutex<Vec<Game>>,
}

/// Id of the game running from the launcher, if any.
pub fn running_game(app: &AppHandle) -> Option<String> {
    app.state::<AppState>().running.lock().unwrap().clone()
}

fn library_path() -> PathBuf {
    store::data_dir().join("library.json")
}

fn scanners() -> Vec<Box<dyn Scanner>> {
    vec![
        Box::new(SteamScanner),
        Box::new(UbisoftScanner),
        Box::new(library::epic::EpicScanner),
        Box::new(library::gog::GogScanner),
        Box::new(library::publisher::PublisherScanner),
        Box::new(ManualScanner { path: store::data_dir().join("manual.json") }),
        Box::new(library::roms::RomScanner { root: dirs::home_dir().unwrap_or_default().join("ROMs") }),
    ]
}

static PROCESS_START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

fn find_game(app: &AppHandle, id: &str) -> Option<Game> {
    app.state::<AppState>().games.lock().unwrap().iter().find(|g| g.id == id).cloned()
}

/// Also finds Steam games that are not installed.
fn find_any(app: &AppHandle, id: &str) -> Option<Game> {
    find_game(app, id).or_else(|| app.state::<AppState>().owned.lock().unwrap().iter().find(|g| g.id == id).cloned())
}

/// The user's Steam games that are not installed.
#[tauri::command]
async fn steam_owned(app: AppHandle) -> Result<Vec<Game>, String> {
    let mut list = tauri::async_runtime::spawn_blocking(steamstore::owned).await.map_err(|e| e.to_string())??;
    let state = app.state::<AppState>();
    let installed: std::collections::HashSet<String> = state.games.lock().unwrap().iter().map(|g| g.id.clone()).collect();
    list.retain(|g| !installed.contains(&g.id));
    *state.owned.lock().unwrap() = list.clone();
    Ok(list)
}

/// Opens Steam's own install or uninstall dialog.
#[tauri::command]
fn steam_dialog(id: String, uninstall: bool) -> Result<(), String> {
    let appid = id.strip_prefix("steam:").filter(|a| !a.is_empty() && a.bytes().all(|b| b.is_ascii_digit())).ok_or("Kein Steam-Spiel")?;
    let url = format!("steam://{}/{appid}", if uninstall { "uninstall" } else { "install" });
    std::process::Command::new("explorer.exe").arg(url).spawn().map(|_| ()).map_err(|e| format!("Steam: {e}"))
}

/// Store trailer of a Steam game.
#[tauri::command]
async fn get_trailer(id: String) -> Option<steamstore::Trailer> {
    let appid = id.strip_prefix("steam:")?.to_string();
    tauri::async_runtime::spawn_blocking(move || steamstore::item(&appid).as_ref().and_then(steamstore::trailer)).await.ok().flatten()
}

/// Settings other Claw owners use for this game.
#[tauri::command]
async fn community_profile(id: String) -> Option<community::Preset> {
    tauri::async_runtime::spawn_blocking(move || community::get(&id)).await.ok().flatten()
}

/// Takes over the community settings; they apply from the next start of the game.
#[tauri::command]
async fn apply_community(id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let p = community::get(&id).ok_or("Kein Community-Profil")?;
        let save = |r: std::io::Result<()>| r.map_err(|e| format!("Nicht gespeichert: {e}"));
        if p.watts > 0 {
            save(profiles::set_for(&profiles_path(), &id, false, msi::Profile::Manual(p.watts)))?;
            save(profiles::set_for(&profiles_path(), &id, true, msi::Profile::Manual(p.watts)))?;
        }
        if p.fps > 0 {
            save(fps::set(&fps_path(), &id, p.fps))?;
        }
        if p.hz > 0 && system::refresh_rates().contains(&p.hz) {
            save(hz::set(&hz_path(), &id, p.hz))?;
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn get_hz(id: String) -> u32 {
    hz::get(&hz_path(), &id)
}

/// Median play time of all owners in minutes.
#[tauri::command]
async fn typical_minutes(id: String) -> Option<u32> {
    let appid = id.strip_prefix("steam:")?.to_string();
    tauri::async_runtime::spawn_blocking(move || steamstore::median_minutes(&appid)).await.ok().flatten()
}

#[tauri::command]
async fn steam_downloads() -> Vec<library::steam::Download> {
    tauri::async_runtime::spawn_blocking(library::steam::downloads).await.unwrap_or_default()
}

type Collections = std::collections::BTreeMap<String, Vec<String>>;

fn collections_path() -> PathBuf {
    store::data_dir().join("collections.json")
}

/// The user's own collections: name -> game ids.
#[tauri::command]
fn get_collections() -> Collections {
    std::fs::read(collections_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

#[tauri::command]
fn set_collections(all: Collections) -> Result<(), String> {
    let tmp = collections_path().with_extension("json.tmp");
    serde_json::to_vec(&all).map_err(std::io::Error::from).and_then(|b| std::fs::write(&tmp, b)).and_then(|_| std::fs::rename(&tmp, collections_path())).map_err(|e| format!("Nicht gespeichert: {e}"))
}

#[tauri::command]
async fn set_sgdb_key(key: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || sgdb::set_key(&store::data_dir().join("settings.json"), &key)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
fn own_background() -> Option<PathBuf> {
    covers::background()
}

/// Writes the bug report and opens it, so the user sees what is in it.
#[tauri::command]
async fn make_report(app: AppHandle) -> Result<PathBuf, String> {
    let version = app.package_info().version.to_string();
    let file = tauri::async_runtime::spawn_blocking(move || report::write(&version)).await.map_err(|e| e.to_string())??;
    let _ = std::process::Command::new("notepad.exe").arg(&file).spawn();
    Ok(file)
}

/// Short vibration of the controller.
#[tauri::command]
fn rumble(strength: f32, ms: u64) {
    input::rumble(strength, ms);
}

/// Stick light in a colour; null = the user's own lighting again.
#[tauri::command]
async fn set_light(rgb: Option<[u8; 3]>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || rgb.map_or_else(light::restore, light::set)).await.map_err(|e| e.to_string())?
}

/// Game freezes while the library is open; None = not possible.
#[tauri::command]
async fn get_freeze(app: AppHandle, id: String) -> Option<bool> {
    let game = find_game(&app, &id)?;
    tauri::async_runtime::spawn_blocking(move || freeze::get(&game)).await.ok().flatten()
}

#[tauri::command]
fn set_freeze(id: String, on: bool) -> Result<(), String> {
    freeze::set(&id, on).map_err(|e| format!("Nicht gespeichert: {e}"))
}

#[derive(serde::Serialize)]
struct Unlock {
    id: String,
    name: String,
    icon: Option<String>,
    time: u64,
}

#[derive(serde::Serialize)]
struct Statistics {
    /// Sessions played through the launcher, oldest first.
    sessions: Vec<playtime::Session>,
    /// Total minutes per game (Steam's count where there is one).
    minutes: std::collections::HashMap<String, u32>,
    /// Steam achievements of the installed games, newest first.
    unlocks: Vec<Unlock>,
}

/// Raw numbers for the statistics page.
#[tauri::command]
async fn statistics(app: AppHandle, english: bool) -> Statistics {
    let games = app.state::<AppState>().games.lock().unwrap().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let own = playtime::load(&store::data_dir().join("playtime.json"));
        let steam = playtime::steam_played();
        let mut minutes = std::collections::HashMap::new();
        let mut unlocks = vec![];
        for g in &games {
            let total = steam.get(g.id.trim_start_matches("steam:")).filter(|_| g.source == library::Source::Steam).and_then(|p| p.minutes).or(own.get(&g.id).and_then(|p| p.minutes));
            if let Some(m) = total.filter(|m| *m > 0) {
                minutes.insert(g.id.clone(), m);
            }
            if g.source == library::Source::Steam {
                let list = achievements::for_game(g, english).ok().flatten().unwrap_or_default();
                unlocks.extend(list.into_iter().filter_map(|a| Some(Unlock { id: g.id.clone(), name: a.name, icon: a.icon, time: a.time? })));
            }
        }
        unlocks.sort_by_key(|u| std::cmp::Reverse(u.time));
        Statistics { sessions: playtime::sessions(&store::data_dir()), minutes, unlocks }
    })
    .await
    .unwrap_or(Statistics { sessions: vec![], minutes: Default::default(), unlocks: vec![] })
}

/// Cover, hero and logo paths (cache, Steam cache or CDN); may download, so it runs off the UI thread.
#[tauri::command]
async fn get_art(app: AppHandle, id: String) -> artwork::Art {
    let Some(game) = find_any(&app, &id) else { return Default::default() };
    tauri::async_runtime::spawn_blocking(move || artwork::art_for(&game)).await.unwrap_or_default()
}

/// Images to choose a cover from.
#[tauri::command]
async fn cover_options(app: AppHandle, id: String) -> Result<Vec<covers::CoverOption>, String> {
    let game = find_game(&app, &id).ok_or("Spiel nicht gefunden")?;
    tauri::async_runtime::spawn_blocking(move || covers::options(&game)).await.map_err(|e| e.to_string())?
}

/// Sets a game's cover (null = automatic) and returns its new art.
#[tauri::command]
async fn set_cover(app: AppHandle, id: String, source: Option<String>) -> Result<artwork::Art, String> {
    let game = find_game(&app, &id).ok_or("Spiel nicht gefunden")?;
    tauri::async_runtime::spawn_blocking(move || covers::set(&game, source.as_deref()).map(|_| artwork::art_for(&game))).await.map_err(|e| e.to_string())?
}

/// Description, playtime, last played and size for the detail page.
#[tauri::command]
async fn get_meta(app: AppHandle, id: String, english: bool) -> meta::GameMeta {
    let Some(game) = find_any(&app, &id) else { return Default::default() };
    tauri::async_runtime::spawn_blocking(move || meta::meta_for(&game, english)).await.unwrap_or_default()
}

/// Steam or RetroAchievements list for the game page; None = the game has none (or none are known).
#[tauri::command]
async fn get_achievements(app: AppHandle, id: String, english: bool) -> Result<Option<Vec<achievements::Achievement>>, String> {
    let Some(game) = find_game(&app, &id) else { return Ok(None) };
    tauri::async_runtime::spawn_blocking(move || achievements::for_game(&game, english)).await.map_err(|e| e.to_string())?
}

/// Connected RetroAchievements user.
#[tauri::command]
fn retro_user() -> Option<String> {
    retro::user()
}

/// Checks and stores the RetroAchievements account; an empty user name disconnects.
#[tauri::command]
async fn retro_connect(user: String, key: String) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || retro::connect(&user, &key)).await.map_err(|e| e.to_string())?
}

fn marks_path() -> PathBuf {
    store::data_dir().join("marks.json")
}

#[derive(serde::Serialize)]
struct Marks {
    favorites: Vec<String>,
    hidden: Vec<String>,
    last_played: std::collections::HashMap<String, u64>,
}

/// Favorites, hidden games and last-played times of the whole library (tabs Zuletzt/Favoriten/Ausgeblendet).
#[tauri::command]
async fn get_marks(app: AppHandle) -> Marks {
    let ids: Vec<String> = app.state::<AppState>().games.lock().unwrap().iter().map(|g| g.id.clone()).collect();
    tauri::async_runtime::spawn_blocking(move || {
        let stored = marks::load(&marks_path());
        let own = playtime::load(&store::data_dir().join("playtime.json"));
        let last_played = marks::last_played(&ids, &playtime::steam_played(), &own);
        Marks { favorites: stored.favorites.into_iter().collect(), hidden: stored.hidden.into_iter().collect(), last_played }
    })
    .await
    .unwrap_or(Marks { favorites: vec![], hidden: vec![], last_played: Default::default() })
}

#[tauri::command]
fn set_mark(id: String, mark: marks::Mark, on: bool) -> Result<(), String> {
    marks::set(&marks_path(), &id, mark, on).map_err(|e| format!("Nicht gespeichert: {e}"))
}

#[derive(serde::Serialize)]
struct SettingsState {
    version: String,
    overlay: bool,
    autostart: bool,
    msi_ok: bool,
    tasks: Vec<(String, bool)>,
    sgdb_key: bool,
    background_recording: Option<bool>,
    quick_key: bool,
}

/// Everything the settings page shows; the MSI and task checks take a moment, so off the main thread.
#[tauri::command]
async fn settings_state(app: AppHandle) -> SettingsState {
    let version = app.package_info().version.to_string();
    tauri::async_runtime::spawn_blocking(move || SettingsState {
        version,
        overlay: overlay::enabled(&overlay::path()),
        autostart: autostart::enabled(),
        msi_ok: msi::answers(),
        tasks: tasks::status(),
        sgdb_key: sgdb::key(&store::data_dir().join("settings.json")).is_some(),
        background_recording: capture::background_recording(),
        quick_key: quickkey::enabled(),
    })
    .await
    .map_err(|e| e.to_string())
    .unwrap_or(SettingsState { version: String::new(), overlay: false, autostart: false, msi_ok: false, tasks: vec![], sgdb_key: false, background_recording: None, quick_key: false })
}

/// Windows visual effects are set to "Adjust for best performance".
#[tauri::command]
fn performance_preset() -> bool {
    winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\VisualEffects")
        .and_then(|k| k.get_value::<u32, _>("VisualFXSetting"))
        .is_ok_and(|v| v == 2)
}

/// Whether this is the Claw 8 AI+; the UI hides the hardware features otherwise.
#[tauri::command]
fn device_supported() -> bool {
    device::supported()
}

#[tauri::command]
fn set_background_recording(on: bool) -> Result<(), String> {
    capture::set_background_recording(on).map_err(|e| format!("Hintergrundaufnahme: {e}"))
}

/// Newest screenshots and clips for the "Aufnahmen" tab.
#[tauri::command]
async fn list_captures() -> Vec<capture::Capture> {
    tauri::async_runtime::spawn_blocking(|| capture::list(&capture::captures_dir(), 120)).await.unwrap_or_default()
}

#[tauri::command]
fn open_capture(path: String) -> Result<(), String> {
    capture::open(&path)
}

static BACKUP: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// One save backup at a time; number of sources that got a new snapshot.
fn run_backup() -> Result<usize, String> {
    let _one = BACKUP.lock().unwrap_or_else(|e| e.into_inner());
    saves::backup(&saves::sources(), &saves::target_root(), &saves::stamp())
}

#[derive(serde::Serialize)]
struct SavesState {
    target: String,
    last: Option<String>,
    sources: Vec<String>,
}

#[tauri::command]
async fn saves_state() -> SavesState {
    tauri::async_runtime::spawn_blocking(|| {
        let (root, sources) = (saves::target_root(), saves::sources());
        SavesState { target: root.display().to_string(), last: saves::last(&sources, &root), sources: sources.iter().map(|s| s.name.to_string()).collect() }
    })
    .await
    .unwrap_or(SavesState { target: String::new(), last: None, sources: vec![] })
}

/// Settings page button. Ok(0): nothing changed since the last snapshots.
#[tauri::command]
async fn backup_saves() -> Result<usize, String> {
    tauri::async_runtime::spawn_blocking(run_backup).await.map_err(|e| e.to_string())?
}

/// Battery wear for the settings page: (design, full charge) in mWh.
#[tauri::command]
async fn battery_health() -> Option<(u32, u32)> {
    tauri::async_runtime::spawn_blocking(system::battery_health).await.ok().flatten()
}

/// Battery charge limit in % (100 = none), read or set through the battery task.
#[tauri::command]
async fn battery_limit(set: Option<u8>) -> Result<u8, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (dir, helper) = (store::data_dir(), store::helper_dir());
        set.map_or_else(|| battery::request(None, &dir, &helper), |p| battery::choose(p, &dir, &helper))
    })
    .await.map_err(|e| e.to_string())?
}

#[tauri::command]
fn set_autostart(on: bool) -> Result<(), String> {
    autostart::set_enabled(on).map_err(|e| format!("Autostart: {e}"))
}

/// Right MSI key: quick menu of the launcher or MSI's own.
#[tauri::command]
async fn set_quick_key(on: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || quickkey::set_enabled(on)).await.map_err(|e| e.to_string())?.map_err(|e| format!("Nicht gespeichert: {e}"))
}

/// Settings page: restarts MSI now (elevated repair task); true when MSI answers afterwards.
#[tauri::command]
async fn repair_msi(app: AppHandle) -> bool {
    tauri::async_runtime::spawn_blocking(move || {
        let ok = {
            let _power = power::LOCK.lock().unwrap_or_else(|e| e.into_inner());
            msirepair::repair_now(msi::answers)
        };
        if ok {
            reapply_power(&app);
        }
        ok
    })
    .await
    .unwrap_or(false)
}

/// Cached library; answers immediately.
#[tauri::command]
fn get_library(state: State<AppState>) -> Vec<Game> {
    state.games.lock().unwrap().clone()
}

/// Scans all sources, stores the cache and emits "library-updated".
#[tauri::command]
async fn rescan(app: AppHandle) -> ScanReport {
    let mut report = tauri::async_runtime::spawn_blocking(|| scan_all(&scanners())).await.unwrap_or_default();
    let state = app.state::<AppState>();
    let mut games = state.games.lock().unwrap();
    report.games = library::merge_with_cache(&report, &games);
    let _ = store::save_library(&library_path(), &report.games);
    *games = report.games.clone();
    drop(games);
    let _ = app.emit("library-updated", &report);
    report
}

fn profiles_path() -> PathBuf {
    store::data_dir().join("profiles.json")
}

#[tauri::command]
fn get_profile(id: String) -> msi::Profile {
    profiles::get_for(&profiles_path(), &id, system::on_ac())
}

fn check_profile(profile: msi::Profile) -> Result<(), String> {
    if let msi::Profile::Manual(w) = profile {
        if !(msi::PL1_MIN..=msi::PL1_MAX).contains(&w) {
            return Err(format!("{w} W liegt außerhalb von {}–{} W", msi::PL1_MIN, msi::PL1_MAX));
        }
    }
    Ok(())
}

#[tauri::command]
fn set_profile(id: String, profile: msi::Profile) -> Result<(), String> {
    check_profile(profile)?;
    profiles::set_for(&profiles_path(), &id, system::on_ac(), profile).map_err(|e| e.to_string())
}

fn power_store() -> PathBuf {
    store::data_dir().join("msi_restore.json")
}

/// Restores the original MSI power state in the background; failures become a visible notice.
fn fps_path() -> PathBuf {
    store::data_dir().join("fps.json")
}

fn fps_store() -> PathBuf {
    store::data_dir().join("fps_restore.json")
}

/// Sets a game's FPS limit (0 = none, restores a pending original) under fps::LOCK.
/// `still_wanted` is checked under the lock: a game that ended meanwhile has already been restored.
fn apply_fps(fps: u32, still_wanted: impl Fn() -> bool) -> Result<(), String> {
    let _fps = fps::LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if !still_wanted() {
        return Err("Spiel ist beendet".into());
    }
    let r = fps::begin(fps, &igcl::get_frame_limit, &igcl::set_frame_limit, &fps_store());
    msi::log(&format!("fps begin {fps} -> {r:?}"));
    r
}

fn fan_path() -> PathBuf {
    store::data_dir().join("fan.json")
}

fn fan_store() -> PathBuf {
    // Written by the elevated fan task only: protected folder (store::helper_dir).
    store::helper_dir().join("fan_restore.json")
}

/// Sets a game's fan level (Standard restores a pending original) under fan::LOCK; see apply_fps.
fn apply_fan(level: fan::Level, still_wanted: impl Fn() -> bool) -> Result<(), String> {
    let _fan = fan::LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if !still_wanted() {
        return Err("Spiel ist beendet".into());
    }
    let r = fantask::apply(level, &fan_store(), &store::data_dir());
    msi::log(&format!("fan begin {level:?} -> {r:?}"));
    r
}

fn hz_path() -> PathBuf {
    store::data_dir().join("hz.json")
}

fn hz_store() -> PathBuf {
    store::data_dir().join("hz_restore.txt")
}

/// Sets a game's refresh rate (0 = Standard, restores a pending original) under hz::LOCK; see apply_fps.
fn apply_hz(hz: u32, still_wanted: impl Fn() -> bool) -> Result<(), String> {
    let _hz = hz::LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if !still_wanted() {
        return Err("Spiel ist beendet".into());
    }
    let r = hz::begin(hz, &system::refresh_rates(), &system::refresh_rate, &system::set_refresh_rate, &hz_store());
    msi::log(&format!("hz begin {hz} -> {r:?}"));
    r
}

/// Saved fan level of a game for the detail page.
#[tauri::command]
fn get_fan(id: String) -> fan::Level {
    fan::get(&fan_path(), &id)
}

/// Saved FPS limit of a game for the detail page (0 = none).
#[tauri::command]
fn get_fps(id: String) -> u32 {
    fps::get(&fps_path(), &id)
}

fn restore_power(app: &AppHandle, why: &str) {
    msi::log(&format!("restore ({why})"));
    stats::stop(&store::data_dir());
    overlay::hide(app);
    let app = app.clone();
    std::thread::spawn(move || {
        {
            let _power = power::LOCK.lock().unwrap_or_else(|e| e.into_inner());
            if let Err(errors) = power::end(&msi::pipe_send, &power_store()) {
                let _ = app.emit("power-notice", format!("Leistung konnte nicht zurückgesetzt werden: {}", errors.join("; ")));
            }
        }
        {
            let _fps = fps::LOCK.lock().unwrap_or_else(|e| e.into_inner());
            if let Err(e) = fps::end(&igcl::set_frame_limit, &fps_store()) {
                msi::log(&format!("fps restore -> {e}"));
                let _ = app.emit("power-notice", format!("FPS-Limit konnte nicht zurückgesetzt werden: {e}"));
            }
        }
        {
            let _hz = hz::LOCK.lock().unwrap_or_else(|e| e.into_inner());
            if let Err(e) = hz::end(&system::set_refresh_rate, &hz_store()) {
                msi::log(&format!("hz restore -> {e}"));
                let _ = app.emit("power-notice", format!("Bildwiederholrate konnte nicht zurückgesetzt werden: {e}"));
            }
        }
        let _fan = fan::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        if let Err(e) = fantask::apply(fan::Level::Standard, &fan_store(), &store::data_dir()) {
            msi::log(&format!("fan restore -> {e}"));
            let _ = app.emit("power-notice", format!("Lüfterkurve konnte nicht zurückgesetzt werden: {e}"));
        }
    });
}

/// MSI lost or may have lost the power mode (restart, standby): sets the running game's again. Without a game, a
/// restore that failed while MSI was hanging is made up for.
fn reapply_power(app: &AppHandle) {
    let _power = power::LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(id) = running_game(app) else {
        // A game that is just starting has its profile already.
        if app.state::<AppState>().launching.load(Ordering::SeqCst) {
            return;
        }
        let r = power::end(&msi::pipe_send, &power_store());
        msi::log(&format!("power again: no game, restore -> {r:?}"));
        return;
    };
    if automatic(&id) {
        AUTO_RESEND.store(true, Ordering::SeqCst);
        return;
    }
    let profile = profiles::get_for(&profiles_path(), &id, system::on_ac());
    let r = power::begin(profile, &msi::pipe_send, &power_store());
    msi::log(&format!("power again: {profile:?} -> {r:?}"));
}

/// After standby: the EC may have reset the fan curve, Windows the refresh rate, MSI the power mode, and the
/// overlay or the FPS measurement may be gone. Re-applies everything for the running game; MSI gets repaired if
/// it stopped answering.
fn on_wake(app: &AppHandle, slept: std::time::Duration) {
    msi::log(&format!("resume: woke after {} s", slept.as_secs()));
    // MSI needs a moment after waking up; only a service that stays silent gets restarted.
    let msi_ok = (0..5).any(|i| {
        std::thread::sleep(std::time::Duration::from_secs(if i == 0 { 0 } else { 3 }));
        msi::answers()
    });
    if msi_ok {
        reapply_power(app);
        battery::keep();
    } else {
        msirepair::kick(msi::answers); // re-applies the power state when done
    }
    let Some(id) = running_game(app) else { return };
    let still = || running_game(app).as_deref() == Some(id.as_str());
    let fan = apply_fan(fan::get(&fan_path(), &id), still);
    let hz = apply_hz(hz::get(&hz_path(), &id), still);
    let fps = apply_fps(fps::get(&fps_path(), &id), still);
    msi::log(&format!("resume: fan {fan:?}, hz {hz:?}, fps {fps:?}"));
    // Not over the launcher or an open quick menu.
    if still() && input::foreground_label(app).is_none() && overlay::enabled(&overlay::path()) {
        overlay::show(app);
    }
    // Restarting the measurement can cost the FPS of a game that already runs (stats.rs), so only when it is dead.
    let measuring = (0..15).any(|_| {
        std::thread::sleep(std::time::Duration::from_secs(1));
        stats::latest(&store::data_dir(), &store::helper_dir()).is_some()
    });
    if still() && !measuring {
        if let Some(dir) = find_game(app, &id).as_ref().and_then(launch::watch_dir) {
            stats::start(&store::data_dir(), &dir);
        }
    }
}

/// While the game runs: on plugging in or unplugging, applies the game's profile for the new power source.
fn follow_power_source(app: AppHandle, id: String, current: std::sync::Arc<std::sync::atomic::AtomicU64>, my_gen: u64) {
    std::thread::spawn(move || {
        let mut was_ac = system::on_ac();
        while current.load(Ordering::SeqCst) == my_gen {
            std::thread::sleep(std::time::Duration::from_secs(3));
            if running_game(&app).as_deref() != Some(id.as_str()) {
                return;
            }
            let ac = system::on_ac();
            if ac == was_ac {
                continue;
            }
            was_ac = ac;
            // With Auto-TDP on, the controller owns the watt limit.
            if automatic(&id) {
                continue;
            }
            let _power = power::LOCK.lock().unwrap_or_else(|e| e.into_inner());
            // Checked under the lock: the end-of-game restore must not be undone.
            if running_game(&app).as_deref() != Some(id.as_str()) {
                return;
            }
            let profile = profiles::get_for(&profiles_path(), &id, ac);
            let r = power::begin(profile, &msi::pipe_send, &power_store());
            msi::log(&format!("power source ac={ac}: {profile:?} -> {r:?}"));
        }
    });
}

/// Starts the game (after applying its performance profile), hides the launcher and brings it back
/// once the game ended. Returns a warning text if the profile could not be applied.
#[tauri::command]
async fn launch(app: AppHandle, id: String) -> Result<Option<String>, String> {
    if app.state::<AppState>().launching.swap(true, Ordering::SeqCst) {
        return Err("Start läuft bereits".into());
    }
    let result = launch_game(&app, id).await;
    app.state::<AppState>().launching.store(false, Ordering::SeqCst);
    result
}

async fn launch_game(app: &AppHandle, id: String) -> Result<Option<String>, String> {
    if running_game(app).as_ref() == Some(&id) {
        quick::to_game(app);
        return Ok(None);
    }
    let game = find_game(app, &id).ok_or("Spiel nicht gefunden")?;
    let profile = profiles::get_for(&profiles_path(), &id, system::on_ac());
    let fps = fps::get(&fps_path(), &id);
    let fan_level = fan::get(&fan_path(), &id);
    let hz = hz::get(&hz_path(), &id);
    // Without a detectable end the original state could not be restored, so no profile then.
    let endless = launch::watch_dir(&game).is_none();
    let warning = tauri::async_runtime::spawn_blocking(move || {
        let wanted = if endless { msi::Profile::Default } else { profile };
        let _power = power::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let begun = power::begin(wanted, &msi::pipe_send, &power_store());
        msi::log(&format!("begin {wanted:?} (endless={endless}) -> {begun:?}"));
        drop(_power);
        let power_warning = match begun {
            Err(e) => Some(format!("Leistungsprofil nicht angewendet: {e}")),
            Ok(()) if endless && profile != msi::Profile::Default => Some("Leistungsprofil für dieses Spiel nicht möglich".into()),
            Ok(()) => None,
        };
        // Like power: without a detectable end the limit could not be lifted again.
        let fps_warning = apply_fps(if endless { 0 } else { fps }, || true).err().map(|e| format!("FPS-Limit nicht angewendet: {e}"));
        let fan_warning = apply_fan(if endless { fan::Level::Standard } else { fan_level }, || true).err().map(|e| format!("Lüfterstufe nicht angewendet: {e}"));
        let hz_warning = apply_hz(if endless { 0 } else { hz }, || true).err().map(|e| format!("Bildwiederholrate nicht angewendet: {e}"));
        let warnings: Vec<String> = power_warning.into_iter().chain(fps_warning).chain(fan_warning).chain(hz_warning).collect();
        (!warnings.is_empty()).then(|| warnings.join(" · "))
    })
    .await
    .map_err(|e| e.to_string())?;
    button::unpin(app);
    let g = game.clone();
    let (not_game, started) = tauri::async_runtime::spawn_blocking(move || (launch::hidden_pids(), launch::start(&g))).await.map_err(|e| e.to_string())?;
    if let Err(e) = started {
        restore_power(app, "start failed");
        return Err(format!("Start fehlgeschlagen: {e}"));
    }
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
    // A newer launch supersedes this watcher; the original state stays on disk for the newest one.
    let state = app.state::<AppState>();
    let my_gen = state.launch_gen.fetch_add(1, Ordering::SeqCst) + 1;
    let current = state.launch_gen.clone();
    // Without a detectable end the quick menu could not restore power, so such games never count as running.
    *state.running.lock().unwrap() = (!endless).then(|| id.clone());
    if !endless {
        follow_power_source(app.clone(), id.clone(), current.clone(), my_gen);
        follow_autotdp(app.clone(), id.clone(), current.clone(), my_gen);
        if let Some(dir) = launch::watch_dir(&game) {
            stats::start(&store::data_dir(), &dir);
        }
        if overlay::enabled(&overlay_path()) {
            overlay::show(app);
        }
    }
    let is_emulator = game.source == library::Source::Emulator;
    let (app_t, app_e, id_t) = (app.clone(), app.clone(), id.clone());
    let (cur_t, cur_e) = (current.clone(), current.clone());
    launch::watch(
        game,
        not_game,
        move || current.load(Ordering::SeqCst) == my_gen,
        // No auto-return on timeout: it would cover a Steam Guard/login dialog. View+Menu brings the launcher back.
        move || {
            // A newer launch owns running, the launcher and the restore file.
            if cur_t.load(Ordering::SeqCst) != my_gen {
                return;
            }
            *app_t.state::<AppState>().running.lock().unwrap() = None;
            restore_power(&app_t, "start timeout");
            let _ = app_t.emit("launch-timeout", serde_json::json!({ "id": id_t }));
        },
        move |played| {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            let minutes = (played.as_secs() / 60) as u32;
            let _ = playtime::record(&store::data_dir().join("playtime.json"), &id, minutes, now);
            playtime::add_session(&store::data_dir(), &id, minutes, now);
            freeze::thaw();
            if cur_e.load(Ordering::SeqCst) != my_gen {
                return;
            }
            *app_e.state::<AppState>().running.lock().unwrap() = None;
            quick::close(&app_e, false);
            show_launcher(&app_e);
            restore_power(&app_e, "game ended");
            if is_emulator {
                std::thread::spawn(|| {
                    let r = run_backup();
                    msi::log(&format!("saves backup after game -> {r:?}"));
                });
            }
            let _ = app_e.emit("game-ended", serde_json::json!({ "id": id }));
        },
    );
    Ok(warning)
}

#[derive(serde::Serialize)]
struct QuickState {
    id: String,
    title: String,
    profile: msi::Profile,
    fps: u32,
    fan: fan::Level,
    hz: u32,
    hz_options: Vec<u32>,
    on_ac: bool,
    overlay: bool,
    autotdp: bool,
    /// Battery goal in hours, 0 = off.
    goal: u32,
    /// Freezes while the library is open; None = not possible.
    freeze: Option<bool>,
}

/// Running game and its profile for the quick menu; None when no game runs.
#[tauri::command]
async fn quick_state(app: AppHandle) -> Option<QuickState> {
    tauri::async_runtime::spawn_blocking(move || read_quick_state(&app)).await.ok().flatten()
}

fn read_quick_state(app: &AppHandle) -> Option<QuickState> {
    let id = running_game(app)?;
    let game = find_game(app, &id);
    let freeze = game.as_ref().and_then(freeze::get);
    let title = game.map(|g| g.title).unwrap_or_else(|| id.clone());
    let on_ac = system::on_ac();
    let profile = profiles::get_for(&profiles_path(), &id, on_ac);
    let fps = fps::get(&fps_path(), &id);
    let fan = fan::get(&fan_path(), &id);
    let hz = hz::get(&hz_path(), &id);
    let hz_options = system::refresh_rates();
    let autotdp = autotdp::get(&autotdp_path(), &id);
    Some(QuickState { id, title, profile, fps, fan, hz, hz_options, on_ac, overlay: overlay::enabled(&overlay_path()), autotdp, goal: goal::hours(), freeze })
}

#[derive(serde::Serialize)]
struct SystemState {
    brightness: Option<u8>,
    volume: Option<u8>,
    battery: Option<system::Battery>,
    wlan: Option<bool>,
    bluetooth: Option<bool>,
}

/// WLAN or Bluetooth on/off (quick menu).
#[tauri::command]
async fn set_radio(kind: system::RadioKind, on: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || system::set_radio(kind, on)).await.map_err(|e| e.to_string())?
}

/// Brightness, volume and battery for the quick menu (refreshed while it is open).
#[tauri::command]
async fn quick_system() -> SystemState {
    tauri::async_runtime::spawn_blocking(|| SystemState {
        brightness: system::brightness().ok(),
        volume: system::volume().ok(),
        battery: system::battery(),
        wlan: system::radio_on(system::RadioKind::Wlan),
        bluetooth: system::radio_on(system::RadioKind::Bluetooth),
    })
        .await
        .unwrap_or(SystemState { brightness: None, volume: None, battery: None, wlan: None, bluetooth: None })
}

#[tauri::command]
async fn set_brightness(value: u8) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || system::set_brightness(value)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn set_volume(value: u8) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || system::set_volume(value)).await.map_err(|e| e.to_string())?
}

/// Saves the refresh rate for the running game and applies it now; the original returns when the game ends.
#[tauri::command]
async fn quick_apply_hz(app: AppHandle, hz: u32) -> Result<(), String> {
    let id = running_game(&app).ok_or("Kein Spiel läuft")?;
    let (app_b, id_b) = (app.clone(), id.clone());
    tauri::async_runtime::spawn_blocking(move || apply_hz(hz, || running_game(&app_b).as_deref() == Some(id_b.as_str())))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("Bildwiederholrate nicht angewendet: {e}"))?;
    hz::set(&hz_path(), &id, hz).map_err(|e| format!("Angewendet, aber nicht gespeichert: {e}"))
}

/// Ends the running game's processes; its watcher then restores the settings and shows the launcher.
#[tauri::command]
async fn quick_end_game(app: AppHandle) -> Result<(), String> {
    let id = running_game(&app).ok_or("Kein Spiel läuft")?;
    let dir = find_game(&app, &id).as_ref().and_then(launch::watch_dir).ok_or("Spielordner unbekannt")?;
    let (ended, refused) = tauri::async_runtime::spawn_blocking(move || launch::kill_in(&dir)).await.map_err(|e| e.to_string())?;
    msi::log(&format!("end game {id}: ended {ended}, refused {refused}"));
    match (ended, refused) {
        (0, 0) => Err("Kein Prozess des Spiels gefunden".into()),
        (_, 0) => Ok(()),
        _ => Err(format!("{refused} Prozess(e) ließen sich nicht beenden")),
    }
}

/// Saves the profile for the running game and applies it now; the original state is restored when the game ends.
#[tauri::command]
async fn quick_apply(app: AppHandle, profile: msi::Profile) -> Result<(), String> {
    check_profile(profile)?;
    let id = running_game(&app).ok_or("Kein Spiel läuft")?;
    let (app_b, id_b) = (app.clone(), id.clone());
    let begun = tauri::async_runtime::spawn_blocking(move || {
        let _power = power::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // The game may have ended meanwhile; its restore must not be undone.
        if running_game(&app_b).as_deref() != Some(id_b.as_str()) {
            return Err("Spiel ist beendet".to_string());
        }
        // A fixed profile ends Auto-TDP; switched off under the lock, so the controller cannot overwrite it.
        let _ = autotdp::set(&autotdp_path(), &id_b, false);
        goal::set(0);
        power::begin(profile, &msi::pipe_send, &power_store())
    })
    .await
    .map_err(|e| e.to_string())?;
    msi::log(&format!("quick {profile:?} -> {begun:?}"));
    begun.map_err(|e| format!("Leistung nicht angewendet: {e}"))?;
    profiles::set_for(&profiles_path(), &id, system::on_ac(), profile).map_err(|e| format!("Angewendet, aber nicht gespeichert: {e}"))
}

fn overlay_path() -> PathBuf {
    overlay::path()
}

fn autotdp_path() -> PathBuf {
    store::data_dir().join("autotdp.json")
}

/// Watt limit Auto-TDP set last (0 = not active), for the overlay.
static AUTO_WATTS: AtomicU32 = AtomicU32::new(0);
/// MSI may have lost the watt limit: Auto-TDP sends it again even when it did not change.
static AUTO_RESEND: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Overlay on/off (global); shown at once when a game runs. Async: creating a window inside a synchronous
/// command blocks on Windows (it runs on the main thread the window needs).
#[tauri::command]
async fn quick_set_overlay(app: AppHandle, on: bool) -> Result<(), String> {
    overlay::set_enabled(&overlay_path(), on).map_err(|e| format!("Nicht gespeichert: {e}"))?;
    if on && running_game(&app).is_some() { overlay::show(&app) } else { overlay::hide(&app) }
    Ok(())
}

/// Auto-TDP on/off for the running game; the controller (follow_autotdp) picks it up within 2 s.
#[tauri::command]
fn quick_set_autotdp(app: AppHandle, on: bool) -> Result<(), String> {
    if on {
        goal::set(0);
    }
    let id = running_game(&app).ok_or("Kein Spiel läuft")?;
    autotdp::set(&autotdp_path(), &id, on).map_err(|e| format!("Nicht gespeichert: {e}"))
}

#[derive(serde::Serialize)]
struct OverlayStats {
    fps: Option<f32>,
    frame_ms: Option<f32>,
    cpu_temp: Option<u8>,
    cpu_load: Option<f32>,
    battery: Option<system::Battery>,
    battery_w: Option<f32>,
    auto_watts: Option<u32>,
}

#[tauri::command]
async fn overlay_stats() -> OverlayStats {
    tauri::async_runtime::spawn_blocking(|| {
        let s = stats::latest(&store::data_dir(), &store::helper_dir()).unwrap_or_default();
        let w = AUTO_WATTS.load(Ordering::SeqCst);
        OverlayStats { fps: s.fps, frame_ms: s.frame_ms, cpu_temp: s.cpu_temp, cpu_load: system::cpu_load(), battery: system::battery(), battery_w: system::battery_watts(), auto_watts: (w > 0).then_some(w) }
    })
    .await
    .unwrap_or(OverlayStats { fps: None, frame_ms: None, cpu_temp: None, cpu_load: None, battery: None, battery_w: None, auto_watts: None })
}

/// Battery goal in hours (0 = off) for the running game; replaces Auto-TDP and the fixed watts while it is on.
#[tauri::command]
fn quick_set_goal(app: AppHandle, hours: u32) -> Result<(), String> {
    if !goal::HOURS.contains(&hours) {
        return Err(format!("{hours} h wird nicht angeboten"));
    }
    let id = running_game(&app).ok_or("Kein Spiel läuft")?;
    if hours > 0 {
        autotdp::set(&autotdp_path(), &id, false).map_err(|e| format!("Nicht gespeichert: {e}"))?;
    }
    goal::set(hours);
    Ok(())
}

/// The launcher sets the watts of this game itself right now.
fn automatic(id: &str) -> bool {
    autotdp::get(&autotdp_path(), id) || (goal::hours() > 0 && !system::on_ac())
}

/// While the game runs and Auto-TDP is on for it: every 2 s one controller step from the measured FPS.
/// A battery goal uses the same loop with a step every 10 s from the measured draw.
fn follow_autotdp(app: AppHandle, id: String, current: std::sync::Arc<AtomicU64>, my_gen: u64) {
    std::thread::spawn(move || {
        let mut state: Option<(u32, u32)> = None; // (watts, calm)
        let (mut round, mut floor, mut low_fps) = (0u32, 0u32, None::<u32>);
        while current.load(Ordering::SeqCst) == my_gen {
            std::thread::sleep(std::time::Duration::from_secs(2));
            if running_game(&app).as_deref() != Some(id.as_str()) {
                AUTO_WATTS.store(0, Ordering::SeqCst);
                return;
            }
            if freeze::active() {
                continue; // a frozen game draws nothing and has no FPS
            }
            let goal = goal::remaining().filter(|_| !system::on_ac());
            if goal.is_none() && low_fps.take().is_some() {
                let _ = apply_fps(fps::get(&fps_path(), &id), || running_game(&app).as_deref() == Some(id.as_str()));
            }
            if !automatic(&id) {
                if state.take().is_some() {
                    AUTO_WATTS.store(0, Ordering::SeqCst);
                    // Switched off: back to the game's own profile instead of the last automatic watt value.
                    let _power = power::LOCK.lock().unwrap_or_else(|e| e.into_inner());
                    if running_game(&app).as_deref() == Some(id.as_str()) {
                        let profile = profiles::get_for(&profiles_path(), &id, system::on_ac());
                        let r = power::begin(profile, &msi::pipe_send, &power_store());
                        msi::log(&format!("autotdp off: {profile:?} -> {r:?}"));
                    }
                }
                continue;
            }
            let (w, calm) = state.unwrap_or_else(|| match profiles::get_for(&profiles_path(), &id, system::on_ac()) {
                msi::Profile::Manual(w) => (w, 0),
                _ => (17, 0),
            });
            let (next, calm, why) = if let Some(hours) = goal {
                round += 1;
                if state.is_some() && round % 5 != 0 {
                    continue;
                }
                let (Some(left), Some(draw)) = (system::battery_left(), system::battery_watts()) else { continue };
                let next = goal::next_watts(w, left, hours, draw);
                // Already at the lowest limit and still too much: fewer frames.
                floor = if w == msi::PL1_MIN && draw > left / hours.max(0.1) + 1.0 { floor + 1 } else { 0 };
                if floor >= 3 {
                    floor = 0;
                    if let Some(f) = goal::lower_fps(low_fps.unwrap_or_else(|| fps::get(&fps_path(), &id))) {
                        let r = apply_fps(f, || running_game(&app).as_deref() == Some(id.as_str()));
                        msi::log(&format!("battery goal: {f} FPS -> {r:?}"));
                        low_fps = Some(f);
                    }
                }
                (next, 0, format!("battery goal {hours:.1} h, {left:.0} Wh, {draw:.1} W"))
            } else {
                let Some(fps) = stats::latest(&store::data_dir(), &store::helper_dir()).and_then(|s| s.fps) else { continue };
                let target = autotdp::target(fps::get(&fps_path(), &id));
                let (next, calm) = autotdp::next_watts(w, fps, target, calm);
                (next, calm, format!("autotdp {fps:.0}/{target} fps"))
            };
            if state.is_none() || next != w || AUTO_RESEND.swap(false, Ordering::SeqCst) {
                let _power = power::LOCK.lock().unwrap_or_else(|e| e.into_inner());
                if running_game(&app).as_deref() != Some(id.as_str()) {
                    return;
                }
                let r = power::begin(msi::Profile::Manual(next), &msi::pipe_send, &power_store());
                msi::log(&format!("{why}: {w} -> {next} W -> {r:?}"));
                if r.is_err() {
                    // Not applied: keep the last value that is really set, try again next round.
                    AUTO_RESEND.store(true, Ordering::SeqCst);
                    continue;
                }
                AUTO_WATTS.store(next, Ordering::SeqCst);
            }
            state = Some((next, calm));
        }
    });
}

/// Saves the FPS limit for the running game and applies it now; lifted again when the game ends.
#[tauri::command]
async fn quick_apply_fps(app: AppHandle, fps: u32) -> Result<(), String> {
    if !fps::valid(fps) {
        return Err(format!("{fps} FPS wird nicht angeboten"));
    }
    let id = running_game(&app).ok_or("Kein Spiel läuft")?;
    let (app_b, id_b) = (app.clone(), id.clone());
    tauri::async_runtime::spawn_blocking(move || apply_fps(fps, || running_game(&app_b).as_deref() == Some(id_b.as_str())))
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("FPS-Limit nicht angewendet: {e}"))?;
    fps::set(&fps_path(), &id, fps).map_err(|e| format!("Angewendet, aber nicht gespeichert: {e}"))
}

/// Saves the fan level for the running game and applies it now; the original curve returns when the game ends.
#[tauri::command]
async fn quick_apply_fan(app: AppHandle, level: fan::Level) -> Result<(), String> {
    let id = running_game(&app).ok_or("Kein Spiel läuft")?;
    let (app_b, id_b) = (app.clone(), id.clone());
    tauri::async_runtime::spawn_blocking(move || apply_fan(level, || running_game(&app_b).as_deref() == Some(id_b.as_str())))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("Lüfterstufe nicht angewendet: {e}"))?;
    fan::set(&fan_path(), &id, level).map_err(|e| format!("Angewendet, aber nicht gespeichert: {e}"))
}

/// B in the quick menu: back to the game.
#[tauri::command]
fn quick_close(app: AppHandle) {
    quick::close(&app, true);
}

/// Y in the quick menu: open the library.
#[tauri::command]
fn quick_library(app: AppHandle) {
    quick::to_library(&app);
}

pub fn show_launcher(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// Appends "ready <epoch_ms>" to %LOCALAPPDATA%\ClawLauncher\startup.log (start-time measurement).
#[tauri::command]
fn report_ready(epoch_ms: u64) {
    let dir = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from(".")).join("ClawLauncher");
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("startup.log")) {
        // Third field: ms since process start, measurable without the deploy script.
        let since_start = PROCESS_START.get().map(|t| t.elapsed().as_millis()).unwrap_or(0);
        let _ = writeln!(f, "ready {epoch_ms} {since_start}");
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    if std::env::args().any(|a| a == tasks::ARG) {
        std::process::exit(if tasks::register_now() { 0 } else { 1 });
    }
    if std::env::args().any(|a| a == battery::ARG) {
        battery::serve(&store::data_path(), &store::helper_dir(), ec::charge_limit, ec::set_charge_limit);
        return;
    }
    if std::env::args().any(|a| a == quickkey::ARG) {
        quickkey::serve(&store::data_path());
        return;
    }
    if std::env::args().any(|a| a == msirepair::ARG) {
        msirepair::serve();
        return;
    }
    if std::env::args().any(|a| a == stats::ARG) {
        stats::serve(&store::data_path(), &store::helper_dir());
        return;
    }
    if std::env::args().any(|a| a == fantask::ARG) {
        fantask::serve(&store::data_path(), &fan_store(), |level| fan::begin(level, &ec::get_curve, &ec::set_curve, &fan_store()));
        return;
    }
    if !cfg!(debug_assertions) && deelevate::restart_without_admin() {
        // This elevated start (AnyFSE, the MSI link) keeps the helper tasks pointing at this exe.
        tasks::ensure();
        return;
    }
    PROCESS_START.get_or_init(std::time::Instant::now);
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            // The MSI link of the Claw button usually follows our own WMI handling of the same press.
            // This runs on the main thread (WM_COPYDATA): creating the quick window here would deadlock.
            if args.iter().any(|a| a.starts_with("msi-mcm:")) {
                let app = app.clone();
                std::thread::spawn(move || quick::on_link(&app));
            } else {
                show_launcher(app);
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .manage(emulators::service::InstallLocks::default())
        .manage(AppState { games: Mutex::new(store::load_library(&library_path())), launch_gen: Arc::new(AtomicU64::new(0)), launching: Default::default(), running: Mutex::new(None), owned: Default::default() })
        .setup(|app| {
            input::spawn(app.handle().clone());
            button::spawn(app.handle().clone());
            quickkey::spawn();
            std::thread::spawn(freeze::recover);
            let repaired = app.handle().clone();
            let _ = msirepair::AFTER.set(Box::new(move || {
                reapply_power(&repaired);
                battery::keep();
            }));
            battery::keep();
            let wake_app = app.handle().clone();
            resume::spawn(move |slept| on_wake(&wake_app, slept));
            if !cfg!(debug_assertions) {
                if let Err(e) = autostart::ensure() {
                    msi::log(&format!("autostart: {e}"));
                }
                if let Err(e) = autostart::claim_msi_protocol() {
                    msi::log(&format!("msi-mcm protocol: {e}"));
                }
                match autostart::fix_anyfse() {
                    Ok(true) => msi::log("anyfse: launcher path updated"),
                    Ok(false) => {}
                    Err(e) => msi::log(&format!("anyfse: {e}")),
                }
            }
            // A crash or shutdown during a profiled game leaves the original state on disk: restore it now.
            if power::pending(&power_store()).is_some() || fps::pending(&fps_store()).is_some() || fan::pending(&fan_store()).is_some() || hz::pending(&hz_store()).is_some() {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(3));
                    restore_power(&handle, "pending after restart");
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![get_library, rescan, launch, report_ready, get_art, get_meta, get_profile, set_profile,
            quick_state, quick_apply, quick_apply_fps, quick_apply_fan, quick_close, quick_library, get_fps, get_fan,
            community_profile, apply_community, get_hz, typical_minutes, steam_downloads, get_collections, set_collections, set_sgdb_key, own_background, make_report, steam_owned, steam_dialog, get_trailer, rumble, set_light, get_freeze, set_freeze, statistics, quick_set_goal, device_supported, set_quick_key, performance_preset, cover_options, set_cover, get_achievements, retro_user, retro_connect, quick_system, set_brightness, set_volume, quick_apply_hz, quick_end_game, get_marks, set_mark, quick_set_overlay, quick_set_autotdp, overlay_stats, set_radio, update::check_update, update::install_update, settings_state, set_autostart, repair_msi, set_background_recording, list_captures, open_capture, battery_limit, battery_health, saves_state, backup_saves,
            emulators::commands::list_emulators, emulators::commands::check_emulator_updates,
            emulators::commands::install_emulator, emulators::commands::launch_emulator])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
