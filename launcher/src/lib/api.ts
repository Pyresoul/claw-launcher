import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Profile } from "./profile";
import { i18n } from "./i18n.svelte";
import type { FanLevel } from "./quick";

export type LaunchTarget =
  | { kind: "url"; url: string }
  | { kind: "exe"; path: string; args: string[] }
  | { kind: "emulator"; emu: string; rom: string; args: string[] };
export type Game = {
  id: string;
  title: string;
  source: "steam" | "ubisoft" | "epic" | "gog" | "ea" | "battlenet" | "manual" | "emulator";
  launch: LaunchTarget;
  install_dir: string | null;
  size_bytes: number | null;
  /** System name for ROM games, e.g. "PlayStation 2". */
  platform: string | null;
};
export type Marks = { favorites: string[]; hidden: string[]; last_played: Record<string, number> };
/** Settings tab. tasks: [task name, set up for this exe]. */
export type SettingsState = { version: string; overlay: boolean; autostart: boolean; msi_ok: boolean; tasks: [string, boolean][]; sgdb_key: boolean; background_recording: boolean | null; quick_key: boolean };
/** Emulator save backups; last = newest snapshot name (yyyy-mm-dd_hh-mm-ss). */
export type SavesState = { target: string; last: string | null; sources: string[] };
export const savesState = () => invoke<SavesState>("saves_state");
export const backupSaves = () => invoke<number>("backup_saves");
/** Battery wear: [design, full charge] in mWh, null when Windows has no report. */
export const batteryHealth = () => invoke<[number, number] | null>("battery_health");
/** Battery charge limit in % (100 = none); set = null only reads. */
export const batteryLimit = (set: number | null = null) => invoke<number>("battery_limit", { set });
/** Settings other Claw owners use; 0 = leave as it is. */
export type Preset = { watts: number; fps: number; hz: number };
export const communityProfile = (id: string) => invoke<Preset | null>("community_profile", { id });
export const applyCommunity = (id: string) => invoke<void>("apply_community", { id });
export const getHz = (id: string) => invoke<number>("get_hz", { id });
/** Median play time of all owners in minutes. */
export const typicalMinutes = (id: string) => invoke<number | null>("typical_minutes", { id });
export type Download = { id: string; title: string; percent: number; paused: boolean };
export const steamDownloads = () => invoke<Download[]>("steam_downloads");
/** Own collections: name -> game ids. */
export type Collections = Record<string, string[]>;
export const getCollections = () => invoke<Collections>("get_collections");
export const setCollections = (all: Collections) => invoke<void>("set_collections", { all });
export const setSgdbKey = (key: string) => invoke<void>("set_sgdb_key", { key });
export const ownBackground = () => invoke<string | null>("own_background");
/** Writes the bug report, opens it and returns its path. */
export const makeReport = () => invoke<string>("make_report");
/** Steam games that are not installed. */
export const steamOwned = () => invoke<Game[]>("steam_owned");
/** Opens Steam's install or uninstall dialog. */
export const steamDialog = (id: string, uninstall: boolean) => invoke<void>("steam_dialog", { id, uninstall });
export type Trailer = { hls: string | null; clip: string | null };
export const getTrailer = (id: string) => invoke<Trailer | null>("get_trailer", { id });
export const rumble = (strength: number, ms: number) => invoke<void>("rumble", { strength, ms });
/** Stick light; null = the user's own lighting. */
export const setLight = (rgb: [number, number, number] | null) => invoke<void>("set_light", { rgb });
export const getFreeze = (id: string) => invoke<boolean | null>("get_freeze", { id });
export const setFreeze = (id: string, on: boolean) => invoke<void>("set_freeze", { id, on });
export const quickSetGoal = (hours: number) => invoke<void>("quick_set_goal", { hours });
export type Session = { id: string; end: number; minutes: number };
export type Statistics = { sessions: Session[]; minutes: Record<string, number>; unlocks: { id: string; name: string; icon: string | null; time: number }[] };
export const statistics = () => invoke<Statistics>("statistics", { english: i18n.lang === "en" });
/** source goes back to setCover; thumb is a URL, or a file path when local. */
export type CoverOption = { source: string; thumb: string; local: boolean };
export const coverOptions = (id: string) => invoke<CoverOption[]>("cover_options", { id });
/** null = automatic cover. */
export const setCover = (id: string, source: string | null) => invoke<Art>("set_cover", { id, source });
/** Steam or RetroAchievements; null = the game has none. */
export type Achievement = { name: string; description: string; icon: string | null; unlocked: boolean; time: number | null; hidden: boolean };
export const getAchievements = (id: string) => invoke<Achievement[] | null>("get_achievements", { id, english: i18n.lang === "en" });
/** Connected RetroAchievements user. */
export const retroUser = () => invoke<string | null>("retro_user");
/** Checks and stores the account; an empty user name disconnects. */
export const retroConnect = (user: string, key: string) => invoke<string | null>("retro_connect", { user, key });
export const setBackgroundRecording = (on: boolean) => invoke<void>("set_background_recording", { on });
/** Game Bar screenshots and clips (Videos\Captures), newest first. */
export type Capture = { path: string; name: string; video: boolean; modified: number };
export const listCaptures = () => invoke<Capture[]>("list_captures");
export const openCapture = (path: string) => invoke<void>("open_capture", { path });
export const settingsState = () => invoke<SettingsState>("settings_state");
export const setAutostart = (on: boolean) => invoke<void>("set_autostart", { on });
export const setQuickKey = (on: boolean) => invoke<void>("set_quick_key", { on });
export const repairMsi = () => invoke<boolean>("repair_msi");
/** Launcher updates (GitHub release repository). */
export const checkUpdate = () => invoke<string | null>("check_update");
export const installUpdate = () => invoke<void>("install_update");
export const getMarks = () => invoke<Marks>("get_marks");
export const setMark = (id: string, mark: "favorite" | "hidden", on: boolean) => invoke<void>("set_mark", { id, mark, on });
export type ScanReport = { games: Game[]; errors: { source: string; message: string }[] };
export type PadEvent =
  | "up" | "down" | "left" | "right"
  | "confirm" | "back" | "details" | "search"
  | "prev_source" | "next_source" | "menu" | "quick_menu";
/** Local file paths; null when the image does not exist. */
export type Art = { cover: string | null; hero: string | null; logo: string | null };
export type GameMeta = {
  description: string | null;
  minutes: number | null;
  last_played: number | null;
  size_bytes: number | null;
};

export type EmuStatus = {
  id: string; name: string; system: string;
  installed: string | null; latest: string | null; has_asset: boolean;
};
export type EmuReport = { emulators: EmuStatus[]; error: string | null };
export type EmuProgress = { id: string; done: number; total: number };
export const listEmulators = () => invoke<EmuStatus[]>("list_emulators");
export const checkEmulatorUpdates = () => invoke<EmuReport>("check_emulator_updates");
export const installEmulator = (id: string) => invoke<EmuStatus>("install_emulator", { id });
export const launchEmulator = (id: string) => invoke<void>("launch_emulator", { id });
export const onEmuProgress = (cb: (p: EmuProgress) => void) => listen<EmuProgress>("emu-progress", (e) => cb(e.payload));

export const getLibrary = () => invoke<Game[]>("get_library");
export const rescan = () => invoke<ScanReport>("rescan");
/** Resolves to a warning text when the performance profile could not be applied. */
export const launchGame = (id: string) => invoke<string | null>("launch", { id });
export const getProfile = (id: string) => invoke<Profile>("get_profile", { id });
export const setProfile = (id: string, profile: Profile) => invoke<void>("set_profile", { id, profile });
export const reportReady = (epochMs: number) => invoke<void>("report_ready", { epochMs });
export const getArt = (id: string) => invoke<Art>("get_art", { id });
export const getMeta = (id: string) => invoke<GameMeta>("get_meta", { id, english: i18n.lang === "en" });
/** URL the webview can load for a local image path. */
export const imageUrl = (path: string | null) => (path ? convertFileSrc(path) : null);

export const onPad = (cb: (e: PadEvent) => void) => listen<PadEvent>("pad", (e) => cb(e.payload));
export const onPowerNotice = (cb: (text: string) => void) => listen<string>("power-notice", (e) => cb(e.payload));
export const onGameEvent = (name: "game-ended" | "launch-timeout", cb: (id: string) => void) =>
  listen<{ id: string }>(name, (e) => cb(e.payload.id));

/** Quick menu (window "quick") over a running game. */
export type QuickState = { id: string; title: string; profile: Profile; fps: number; fan: FanLevel; hz: number; hz_options: number[]; on_ac: boolean; overlay: boolean; autotdp: boolean; /** Battery goal in hours, 0 = off. */ goal: number; /** Freezes while the library is open; null = not possible. */ freeze: boolean | null };
export const quickSetOverlay = (on: boolean) => invoke<void>("quick_set_overlay", { on });
export const quickSetAutotdp = (on: boolean) => invoke<void>("quick_set_autotdp", { on });
export type OverlayStats = { fps: number | null; frame_ms: number | null; cpu_temp: number | null; cpu_load: number | null; battery: Battery | null; battery_w: number | null; auto_watts: number | null };
export const overlayStats = () => invoke<OverlayStats>("overlay_stats");
export type Battery = { percent: number; charging: boolean; minutes: number | null };
export type SystemState = { brightness: number | null; volume: number | null; battery: Battery | null; wlan: boolean | null; bluetooth: boolean | null };
export const setRadio = (kind: "wlan" | "bluetooth", on: boolean) => invoke<void>("set_radio", { kind, on });
export const quickSystem = () => invoke<SystemState>("quick_system");
export const setBrightness = (value: number) => invoke<void>("set_brightness", { value });
export const setVolume = (value: number) => invoke<void>("set_volume", { value });
export const quickApplyHz = (hz: number) => invoke<void>("quick_apply_hz", { hz });
export const quickEndGame = () => invoke<void>("quick_end_game");
export const quickState = () => invoke<QuickState | null>("quick_state");
export const quickApply = (profile: Profile) => invoke<void>("quick_apply", { profile });
export const quickApplyFps = (fps: number) => invoke<void>("quick_apply_fps", { fps });
export const getFps = (id: string) => invoke<number>("get_fps", { id });
export const quickApplyFan = (level: FanLevel) => invoke<void>("quick_apply_fan", { level });
export const getFan = (id: string) => invoke<FanLevel>("get_fan", { id });
export const quickClose = () => invoke<void>("quick_close");
export const quickLibrary = () => invoke<void>("quick_library");
export const onQuickPad = (cb: (e: PadEvent) => void) => listen<PadEvent>("quick-pad", (e) => cb(e.payload));
export const onQuickOpen = (cb: () => void) => listen("quick-open", () => cb());
