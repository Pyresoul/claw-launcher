/** German or English: the choice from the settings tab, else the Windows language. */
export type Lang = "de" | "en";
const KEY = "lang";

function initial(): Lang {
  if (typeof window === "undefined") return "de"; // tests
  const saved = localStorage.getItem(KEY);
  if (saved === "de" || saved === "en") return saved;
  return navigator.language.startsWith("de") ? "de" : "en";
}

export const i18n = $state<{ lang: Lang }>({ lang: initial() });

export function setLang(lang: Lang) {
  i18n.lang = lang;
  localStorage.setItem(KEY, lang);
}

// The quick menu and overlay are windows of their own: they follow a change made in the library.
if (typeof window !== "undefined") {
  window.addEventListener("storage", (e) => {
    if (e.key === KEY) i18n.lang = initial();
  });
}

export const tr = (de: string, en: string) => (i18n.lang === "de" ? de : en);
/** 24-hour times in both languages. */
export const locale = () => tr("de-DE", "en-GB");

/** Backend messages are German and often nested ("X: Y"), so known parts get replaced. Unknown text stays. */
const ERRORS: [string, string][] = [
  ["Nur auf dem MSI Claw 8 AI+ verfügbar", "Only available on the MSI Claw 8 AI+"],
  ["Kein Community-Profil", "No community profile"],
  ["Ordner Dokumente nicht gefunden", "Documents folder not found"],
  ["Steam nicht gefunden", "Steam not found"],
  ["Steam-Bibliothek nicht lesbar", "Steam library not readable"],
  ["Steam-Store nicht erreichbar", "Steam store not reachable"],
  ["Kein Steam-Spiel", "Not a Steam game"],
  ["Controller-Licht nicht gefunden", "Controller light not found"],
  ["Controller-Licht antwortet nicht", "Controller light does not answer"],
  ["Controller-Licht", "Controller light"],
  ["h wird nicht angeboten", "h is not offered"],
  ["SteamGridDB nicht erreichbar", "SteamGridDB not reachable"],
  ["Das ist kein PNG-, JPG- oder WebP-Bild", "This is not a PNG, JPG or WebP image"],
  ["Dieses Bild wird nicht angeboten", "This image is not offered"],
  ["Bild nicht lesbar", "Image not readable"],
  ["RetroAchievements nicht erreichbar", "RetroAchievements not reachable"],
  ["Schlüssel falsch oder keine Verbindung", "wrong key or no connection"],
  ["Benutzername nicht gefunden", "user name not found"],
  ["Diese Ladegrenze wird nicht angeboten", "This charge limit is not offered"],
  ["Lüfter-Auftrag nicht geschrieben", "Fan request could not be written"],
  ["Auftrag nicht geschrieben", "Request could not be written"],
  ["fehlt: Installer erneut ausführen", "is missing: run the installer again"],
  ["fehlt oder startet nicht", "is missing or does not start"],
  ["Akku-Aufgabe antwortet nicht", "Battery task does not answer"],
  ["Lüfter-Aufgabe antwortet nicht", "Fan task does not answer"],
  ["Lüfter-Aufgabe", "Fan task"],
  ["Aufgabe ClawLauncher", "Task ClawLauncher"],
  ["Keine Aufnahme", "Not a capture"],
  ["EC hat die Lüfterkurve abgelehnt", "The device rejected the fan curve"],
  ["EC hat die Lüfterkurve nicht übernommen", "The device did not accept the fan curve"],
  ["EC hat die Ladegrenze abgelehnt", "The device rejected the charge limit"],
  ["Lüfterkurve des Geräts nicht eindeutig lesbar", "The device's fan curve could not be read reliably"],
  ["berechnete Lüfterkurve ungültig", "calculated fan curve is invalid"],
  ["Ladegrenze unerwartet", "Unexpected charge limit"],
  ["wird nicht unterstützt", "is not supported"],
  ["Archivformat", "Archive format"],
  ["Update-Prüfung nicht möglich", "Update check not possible"],
  ["Update-Prüfung", "Update check"],
  ["Kein Update gefunden", "No update found"],
  ["Update fehlgeschlagen", "Update failed"],
  ["Unbekannter Emulator", "Unknown emulator"],
  ["Keine Version gefunden (GitHub nicht erreichbar?)", "No version found (GitHub not reachable?)"],
  ["Emulator ist nicht installiert", "Emulator is not installed"],
  ["ist nicht installiert – im Tab Emulatoren installieren", "is not installed – install it in the Emulators tab"],
  ["läuft bereits – bitte erst beenden", "is already running – please close it first"],
  ["Start läuft bereits", "Already starting"],
  ["läuft bereits", "already running"],
  ["Start fehlgeschlagen", "Start failed"],
  ["Kein Windows-Download gefunden", "No Windows download found"],
  ["Prüfsumme stimmt nicht", "Checksum does not match"],
  ["Emulator-Programm nicht im Archiv gefunden", "Emulator program not found in the archive"],
  ["Alte Version ist noch in Benutzung", "Old version is still in use"],
  ["Download fehlgeschlagen", "Download failed"],
  ["Download abgebrochen", "Download interrupted"],
  ["bietet das Display nicht an", "is not offered by the display"],
  ["FPS wird nicht angeboten", "FPS is not offered"],
  ["Intel-Treiber hat das Limit nicht übernommen", "The Intel driver did not accept the limit"],
  ["Intel-Treiber nicht gefunden", "Intel driver not found"],
  ["Intel-Treiber zu alt", "Intel driver too old"],
  ["Nicht gespeichert", "Not saved"],
  ["Angewendet, aber nicht gespeichert", "Applied, but not saved"],
  ["liegt außerhalb von", "is outside"],
  ["Spiel ist beendet", "The game has ended"],
  ["Kein Spiel läuft", "No game is running"],
  ["Spiel nicht gefunden", "Game not found"],
  ["Spielordner unbekannt", "Game folder unknown"],
  ["Kein Prozess des Spiels gefunden", "No process of the game found"],
  ["Prozess(e) ließen sich nicht beenden", "process(es) could not be ended"],
  ["Leistung konnte nicht zurückgesetzt werden", "Power could not be reset"],
  ["FPS-Limit konnte nicht zurückgesetzt werden", "FPS limit could not be reset"],
  ["Bildwiederholrate konnte nicht zurückgesetzt werden", "Refresh rate could not be reset"],
  ["Lüfterkurve konnte nicht zurückgesetzt werden", "Fan curve could not be reset"],
  ["Leistungsprofil für dieses Spiel nicht möglich", "Power profile not possible for this game"],
  ["Leistungsprofil nicht angewendet", "Power profile not applied"],
  ["Leistung nicht angewendet", "Power not applied"],
  ["FPS-Limit nicht angewendet", "FPS limit not applied"],
  ["Lüfterstufe nicht angewendet", "Fan level not applied"],
  ["Bildwiederholrate nicht angewendet", "Refresh rate not applied"],
  ["Scanner abgestürzt", "Scanner crashed"],
  ["Unbekannter MSI-Modus", "Unknown MSI mode"],
  ["W nicht übernommen", "W: not accepted"],
  ["MSI hat ", "MSI, "],
  ["MSI-Dienst nicht erreichbar", "MSI service not reachable"],
  ["MSI-Dienst antwortet nicht", "MSI service does not answer"],
  ["MB sind zu viel für Spielstände", "MB is too much for saves"],
  ["Nicht gesichert", "Not backed up"],
  ["Display ohne Helligkeitsregelung", "Display has no brightness control"],
  ["Windows erlaubt das Schalten nicht (Datenschutz-Einstellung Funkempfang)", "Windows does not allow switching (privacy setting for radios)"],
  ["Kein solcher Funk im Gerät", "The device has no such radio"],
  ["Windows hat abgelehnt", "Windows refused"],
  ["Kein Audiogerät", "No audio device"],
  ["Lautstärke", "Volume"],
  ["Helligkeit", "Brightness"],
  ["Displaymodus nicht lesbar", "Display mode not readable"],
  ["Display lehnt", "Display refuses"],
  ["Hintergrundaufnahme", "Background recording"],
];
ERRORS.sort((a, b) => b[0].length - a[0].length); // "Update-Prüfung nicht möglich" before "Update-Prüfung"

export function errText(err: unknown): string {
  const s = String(err);
  return i18n.lang === "de" ? s : ERRORS.reduce((t, [de, en]) => t.replaceAll(de, en), s);
}
