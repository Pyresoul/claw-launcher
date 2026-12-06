<script module lang="ts">
  // Outlives a tab switch: an update install or MSI restart must not be started twice.
  let busy = $state(false);
</script>

<script lang="ts">
  import { onMount } from "svelte";
  import { backupSaves, batteryHealth, batteryLimit, checkUpdate, savesState, type SavesState, installUpdate, quickSetOverlay, repairMsi, setAutostart, setBackgroundRecording, settingsState, type PadEvent, type SettingsState } from "./api";
  import { device } from "./device.svelte";
  import { errText, i18n, setLang, tr } from "./i18n.svelte";

  let s = $state<SettingsState | null>(null);
  let focus = $state(0);
  let status = $state("");
  let update = $state<string | null>(null);
  let limit = $state<number | null>(null);
  let limitError = $state("");
  const LIMITS = [60, 80, 100];
  let health = $state<[number, number] | null | undefined>(undefined);
  let saves = $state<SavesState | null>(null);
  /** 2026-12-06_16-05-09 -> 06.12. 16:05 / 12-06 16:05 */
  const shortStamp = (s: string) => `${tr(`${s.slice(8, 10)}.${s.slice(5, 7)}.`, s.slice(5, 10))} ${s.slice(11, 13)}:${s.slice(14, 16)}`;

  let help = $state(false);
  const shortcuts: [string, [string, string][]][] = $derived([
    [tr("Überall, auch im Spiel", "Everywhere, also in games"), [
      [tr("Claw-Taste", "Claw button"), tr("Schnellmenü im Spiel, sonst Bibliothek", "Quick menu in a game, otherwise the library")],
      [tr("View + Menü (1 s halten)", "View + Menu (hold 1 s)"), tr("wie die Claw-Taste", "same as the Claw button")],
      ["View + Y", "Screenshot"],
      ["View + X", tr("Clip der letzten 30 Sekunden", "Clip of the last 30 seconds")],
    ]],
    [tr("Bibliothek", "Library"), [
      ["LB / RB", tr("Tab wechseln", "Switch tabs")],
      ["A", tr("Spiel öffnen", "Open game")],
      ["Y", tr("Suchen", "Search")],
      ["B", tr("Suche löschen", "Clear search")],
      [tr("Menü", "Menu"), tr("Update installieren, wenn eins bereit ist", "Install an update when one is ready")],
    ]],
    [tr("Spielseite", "Game page"), [
      ["A", tr("Spielen", "Play")],
      ["X", tr("Leistung", "Power")],
      ["Y", tr("Favorit an/aus", "Favorite on/off")],
      [tr("Menü", "Menu"), tr("Aus- oder einblenden", "Hide or unhide")],
      ["B", tr("Zurück", "Back")],
    ]],
    [tr("Schnellmenü", "Quick menu"), [
      ["A", tr("Anwenden", "Apply")],
      [tr("Links / Rechts", "Left / Right"), tr("Helligkeit und Lautstärke ändern", "Change brightness and volume")],
      ["Y", tr("Zur Bibliothek", "To the library")],
      ["B", tr("Zurück ins Spiel", "Back to the game")],
    ]],
    [tr("Emulatoren", "Emulators"), [
      ["A", tr("Starten oder installieren", "Start or install")],
      ["X", tr("Aktualisieren", "Update")],
    ]],
  ]);

  type Row = { id: "help" | "lang" | "update" | "overlay" | "autostart" | "saves" | "health" | "battery" | "clips" | "msi" | "tasks" | "sgdb"; label: string; value: string; action: string | null; warn?: boolean };

  const rows: Row[] = $derived.by(() => {
    if (!s) return [];
    const tasksOk = s.tasks.filter(([, ok]) => ok).length;
    const all: Row[] = [
      { id: "update", label: "Version", value: update ? tr(`${s.version}, Update ${update} bereit`, `${s.version}, update ${update} ready`) : s.version, action: update ? tr("Update installieren", "Install update") : tr("Nach Updates suchen", "Check for updates") },
      { id: "help", label: tr("Tastenkürzel", "Shortcuts"), value: "", action: tr("Anzeigen", "Show") },
      { id: "lang", label: "Sprache / Language", value: tr("Deutsch", "English"), action: tr("English", "Deutsch") },
      { id: "overlay", label: tr("Overlay im Spiel", "Overlay in games"), value: s.overlay ? tr("An", "On") : tr("Aus", "Off"), action: s.overlay ? tr("Ausschalten", "Turn off") : tr("Einschalten", "Turn on") },
      { id: "autostart", label: tr("Mit Windows starten", "Start with Windows"), value: s.autostart ? tr("An", "On") : tr("Aus", "Off"), action: s.autostart ? tr("Ausschalten", "Turn off") : tr("Einschalten", "Turn on") },
      {
        id: "saves",
        label: tr("Spielstände sichern (Emulatoren)", "Back up saves (emulators)"),
        value: !saves
          ? tr("wird gelesen …", "reading …")
          : saves.sources.length === 0
            ? tr("Keine Spielstände gefunden", "No saves found")
            : saves.last
              ? tr(`Zuletzt ${shortStamp(saves.last)}, ${saves.sources.length} Quellen`, `Last ${shortStamp(saves.last)}, ${saves.sources.length} sources`)
              : tr(`Noch keine Sicherung, ${saves.sources.length} Quellen`, `No backup yet, ${saves.sources.length} sources`),
        action: saves?.sources.length ? tr("Jetzt sichern", "Back up now") : null,
      },
      {
        id: "health",
        label: tr("Akku-Zustand", "Battery health"),
        value:
          health === undefined
            ? tr("wird gelesen …", "reading …")
            : health === null
              ? tr("nicht verfügbar", "not available")
              : `${Math.round((health[1] / health[0]) * 100)} % ${tr("der Neukapazität", "of the original capacity")} (${(health[1] / 1000).toFixed(1)} ${tr("von", "of")} ${(health[0] / 1000).toFixed(1)} Wh)`,
        action: null,
      },
      {
        id: "battery",
        label: tr("Ladegrenze (schont den Akku)", "Charge limit (protects the battery)"),
        value: limit === null ? errText(limitError) || tr("wird gelesen …", "reading …") : limit >= 100 ? tr("Aus, lädt bis 100 %", "Off, charges to 100 %") : tr(`lädt bis ${limit} %`, `charges to ${limit} %`),
        action: limit === null ? null : `${tr("Auf", "Set to")} ${next(limit) >= 100 ? tr("100 % (aus)", "100 % (off)") : next(limit) + " %"}`,
        warn: !!limitError,
      },
      {
        id: "clips",
        label: tr("Clips (View + X, Screenshot: View + Y)", "Clips (View + X, screenshot: View + Y)"),
        value: s.background_recording ? tr("Hintergrundaufnahme an", "Background recording on") : tr("Hintergrundaufnahme aus: nur Screenshots", "Background recording off: screenshots only"),
        action: s.background_recording ? tr("Ausschalten", "Turn off") : tr("Einschalten", "Turn on"),
      },
      { id: "msi", label: tr("MSI-Dienst (Leistung, Auto-TDP)", "MSI service (power, Auto TDP)"), value: s.msi_ok ? tr("Antwortet", "Answering") : tr("Antwortet nicht", "Not answering"), action: tr("Jetzt neu starten", "Restart now"), warn: !s.msi_ok },
      {
        id: "tasks",
        label: tr("Hilfsaufgaben (Lüfter, Messung, Reparatur)", "Helper tasks (fan, stats, repair)"),
        value: tasksOk === s.tasks.length ? tr(`${tasksOk} von ${s.tasks.length} eingerichtet`, `${tasksOk} of ${s.tasks.length} set up`) : tr(`${tasksOk} von ${s.tasks.length}: Installer erneut ausführen`, `${tasksOk} of ${s.tasks.length}: run the installer again`),
        action: null,
        warn: tasksOk < s.tasks.length,
      },
      { id: "sgdb", label: tr("SteamGridDB-Schlüssel (Cover-Suche)", "SteamGridDB key (cover search)"), value: s.sgdb_key ? tr("Hinterlegt", "Saved") : tr("Fehlt: in settings.json eintragen", "Missing: add it to settings.json"), action: null },
    ];
    return device.supported ? all : all.filter((r) => r.id !== "battery" && r.id !== "msi");
  });

  function next(l: number) {
    return LIMITS[(LIMITS.indexOf(l) + 1) % LIMITS.length] ?? 80;
  }

  async function load() {
    savesState().then((v) => (saves = v)).catch(() => {});
    if (health === undefined) batteryHealth().then((h) => (health = h)).catch(() => (health = null));
    batteryLimit().then((l) => { limit = l; limitError = ""; }).catch((e) => (limitError = String(e)));
    s = await settingsState().catch(() => null);
  }

  async function act(row: Row) {
    busy = true;
    try {
      if (row.id === "update") {
        if (update) {
          status = tr(`Update ${update} wird geladen. Bitte die Windows-Abfrage bestätigen`, `Downloading update ${update}. Please confirm the Windows prompt`);
          await installUpdate();
        } else {
          status = tr("Suche nach Updates …", "Checking for updates …");
          update = await checkUpdate();
          status = update ? tr(`Update ${update} verfügbar`, `Update ${update} available`) : tr("Keine neuere Version", "No newer version");
        }
      } else if (row.id === "overlay") {
        await quickSetOverlay(!s!.overlay);
        status = s!.overlay ? tr("Overlay aus", "Overlay off") : tr("Overlay an", "Overlay on");
      } else if (row.id === "autostart") {
        await setAutostart(!s!.autostart);
        status = s!.autostart ? tr("Startet nicht mehr mit Windows", "No longer starts with Windows") : tr("Startet mit Windows", "Starts with Windows");
      } else if (row.id === "saves") {
        status = tr("Sichere Spielstände …", "Backing up saves …");
        const made = await backupSaves();
        status = made ? tr(`Gesichert nach ${saves?.target}`, `Backed up to ${saves?.target}`) : tr("Nichts geändert seit der letzten Sicherung", "Nothing changed since the last backup");
      } else if (row.id === "battery" && limit !== null) {
        limit = await batteryLimit(next(limit));
        status = limit >= 100 ? tr("Ladegrenze aus", "Charge limit off") : tr(`Lädt jetzt nur bis ${limit} %`, `Now only charges to ${limit} %`);
      } else if (row.id === "clips") {
        await setBackgroundRecording(!s!.background_recording);
        status = s!.background_recording ? tr("Hintergrundaufnahme aus", "Background recording off") : tr("Hintergrundaufnahme an: View + X speichert die letzten 30 Sekunden", "Background recording on: View + X saves the last 30 seconds");
      } else if (row.id === "msi") {
        status = tr("MSI wird neu gestartet, das dauert bis zu einer Minute …", "Restarting MSI, this takes up to a minute …");
        status = (await repairMsi()) ? tr("MSI antwortet wieder", "MSI is answering again") : tr("MSI antwortet weiterhin nicht. Ein Neustart des Claw hilft", "MSI still does not answer. Restarting the Claw helps");
      }
      await load();
    } catch (err) {
      status = errText(err);
    } finally {
      busy = false;
    }
  }

  /** Pad input while the settings tab is shown (called by the page). */
  export function handle(e: PadEvent) {
    if (busy) return;
    if (help) {
      if (e === "back" || e === "confirm") help = false;
      return;
    }
    if (e === "up") focus = Math.max(0, focus - 1);
    else if (e === "down") focus = Math.min(rows.length - 1, focus + 1);
    else if (e === "confirm" && rows[focus]?.id === "help") help = true;
    else if (e === "confirm" && rows[focus]?.id === "lang") setLang(i18n.lang === "de" ? "en" : "de");
    else if (e === "confirm" && rows[focus]?.action) act(rows[focus]);
  }

  $effect(() => {
    if (help) return; // closing the help brings the focused row back into view
    document.getElementById(`set-${focus}`)?.scrollIntoView({ block: "nearest" });
  });

  onMount(load);
</script>

<section class="settings">
  {#if !s}
    <p class="empty">{tr("Einstellungen werden geladen …", "Loading settings …")}</p>
  {:else if help}
    <div class="help">
      {#each shortcuts as [title, keys]}
        <section>
          <h2>{title}</h2>
          <dl>
            {#each keys as [key, what]}<div><dt>{key}</dt><dd>{what}</dd></div>{/each}
          </dl>
        </section>
      {/each}
      <p class="action"><b>B</b>{tr("Schließen", "Close")}</p>
    </div>
  {:else}
    <ul>
      {#each rows as r, i (r.id)}
        <li id="set-{i}" class:focus={i === focus} class:warn={r.warn}>
          <span class="label">{r.label}</span>
          <span class="value">{r.value}</span>
          {#if r.action && i === focus}<span class="action"><b>A</b>{r.action}</span>{/if}
        </li>
      {/each}
    </ul>
    <p class="status" aria-live="polite">{status}</p>
  {/if}
</section>

<style>
  .settings { padding: 2rem 0.75rem 3rem; max-width: 62rem; flex: 1; min-height: 0; overflow-y: auto; scrollbar-width: none; }
  ul { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 0.625rem; }
  li {
    display: grid; grid-template-columns: 1fr auto auto; align-items: center; gap: 1.5rem;
    padding: 1.125rem 1.5rem; border-radius: 0.875rem; background: rgba(255, 255, 255, 0.08); backdrop-filter: blur(0.75rem);
    transition: transform 120ms ease-out;
  }
  .label { font-size: 1.25rem; font-weight: 600; }
  .value { font-size: 1.125rem; color: rgba(238, 241, 247, 0.7); }
  li.warn .value { color: #ffb4a8; }
  li.focus { background: #eef1f7; color: #10131c; transform: scale(1.01); box-shadow: 0 0 3rem rgba(150, 190, 255, 0.35); }
  li.focus .value { color: rgba(16, 19, 28, 0.65); }
  li.focus.warn .value { color: #a3260f; }
  .action { display: inline-flex; align-items: center; gap: 0.5rem; font-size: 1rem; font-weight: 600; }
  .action b { display: inline-grid; place-items: center; width: 1.625rem; height: 1.625rem; border-radius: 50%; background: #10131c; color: #eef1f7; font-size: 0.875rem; }
  .help { columns: 2; column-gap: 3rem; }
  .help section { break-inside: avoid; margin-bottom: 1.75rem; }
  .help h2 { margin: 0 0 0.625rem; font-size: 1.25rem; font-weight: 600; }
  .help dl { margin: 0; }
  .help dl div { display: grid; grid-template-columns: 11rem 1fr; gap: 1rem; padding: 0.375rem 0; font-size: 1.0625rem; }
  .help dt { font-weight: 600; }
  .help dd { margin: 0; color: rgba(238, 241, 247, 0.75); }
  .status { margin: 1.25rem 0 0; min-height: 1.5rem; font-size: 1.0625rem; color: rgba(238, 241, 247, 0.75); }
  .empty { font-size: 1.375rem; color: rgba(238, 241, 247, 0.65); }
  @media (prefers-reduced-motion: reduce) { li { transition: none; } }
</style>
