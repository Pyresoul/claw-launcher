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
export type SettingsState = { version: string; overlay: boolean; autostart: boolean; msi_ok: boolean; tasks: [string, boolean][]; sgdb_key: boolean; background_recording: boolean | null };
/** Emulator save backups; last = newest snapshot name (yyyy-mm-dd_hh-mm-ss). */
export type SavesState = { target: string; last: string | null; sources: string[] };
export const savesState = () => invoke<SavesState>("saves_state");
export const backupSaves = () => invoke<number>("backup_saves");
/** Battery wear: [design, full charge] in mWh, null when Windows has no report. */
export const batteryHealth = () => invoke<[number, number] | null>("battery_health");
/** Battery charge limit in % (100 = none); set = null only reads. */
export const batteryLimit = (set: number | null = null) => invoke<number>("battery_limit", { set });
export const setBackgroundRecording = (on: boolean) => invoke<void>("set_background_recording", { on });
/** Game Bar screenshots and clips (Videos\Captures), newest first. */
export type Capture = { path: string; name: string; video: boolean; modified: number };
export const listCaptures = () => invoke<Capture[]>("list_captures");
export const openCapture = (path: string) => invoke<void>("open_capture", { path });
export const settingsState = () => invoke<SettingsState>("settings_state");
export const setAutostart = (on: boolean) => invoke<void>("set_autostart", { on });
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
export type QuickState = { id: string; title: string; profile: Profile; fps: number; fan: FanLevel; hz: number; hz_options: number[]; on_ac: boolean; overlay: boolean; autotdp: boolean };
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
