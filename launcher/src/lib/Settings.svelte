<script module lang="ts">
  // Outlives a tab switch: an update install or MSI restart must not be started twice.
  let busy = $state(false);
</script>

<script lang="ts">
  import { onMount } from "svelte";
  import { backupSaves, batteryHealth, batteryLimit, checkUpdate, makeReport, retroConnect, retroUser, setSgdbKey, savesState, type SavesState, installUpdate, quickSetOverlay, repairMsi, setAutostart, setBackgroundRecording, setQuickKey, settingsState, type PadEvent, type SettingsState } from "./api";
  import { device } from "./device.svelte";
  import { motion, setMotion } from "./motion.svelte";
  import { look, setOwnBackground, setTheme, THEMES, themeName } from "./theme.svelte";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { prefs, setPref, type Pref } from "./prefs.svelte";
  import { errText, i18n, setLang, tr } from "./i18n.svelte";

  /** available: update found at launcher start. */
  let { available, onclose, onsetup }: { available: string | null; onclose: () => void; onsetup: () => void } = $props();

  let s = $state<SettingsState | null>(null);
  let focus = $state(0);
  let status = $state("");
  // svelte-ignore state_referenced_locally
  let update = $state<string | null>(available);
  let retro = $state<string | null>(null);
  let form = $state<false | "retro" | "sgdb">(false); // account or key to type in
  let user = $state("");
  let key = $state("");
  let userField: HTMLInputElement | undefined = $state();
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
      [tr("Claw-Taste", "Claw button"), s?.quick_key ? tr("Wechselt zwischen Spiel und Bibliothek", "Switches between game and library") : tr("Schnellmenü im Spiel, sonst Bibliothek", "Quick menu in a game, otherwise the library")],
      [tr("View + Menü (1 s halten)", "View + Menu (hold 1 s)"), tr("Schnellmenü im Spiel, sonst Bibliothek", "Quick menu in a game, otherwise the library")],
      [tr("Rechte Taste", "Right key"), s?.quick_key ? tr("Schnellmenü", "Quick menu") : tr("MSI-Menü (in den Einstellungen änderbar)", "MSI menu (can be changed in the settings)")],
      ["View + Y", "Screenshot"],
      ["View + X", tr("Clip der letzten 30 Sekunden", "Clip of the last 30 seconds")],
    ]],
    [tr("Bibliothek", "Library"), [
      ["LB / RB", tr("Tab wechseln", "Switch tabs")],
      ["A", tr("Spiel öffnen", "Open game")],
      ["Y", tr("Suchen", "Search")],
      ["B", tr("Suche löschen", "Clear search")],
      [tr("Menü", "Menu"), tr("Einstellungen öffnen", "Open settings")],
    ]],
    [tr("Spielseite", "Game page"), [
      ["A", tr("Spielen", "Play")],
      ["X", tr("Leistung", "Power")],
      ["RB", tr("Erfolge", "Achievements")],
      ["Y", tr("Favorit an/aus", "Favorite on/off")],
      [tr("Menü", "Menu"), tr("Cover, Sammlungen, Einfrieren, Deinstallieren", "Cover, collections, freeze, uninstall")],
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

  type Row = { id: "setup" | "theme" | "background" | "report" | Pref | "quickkey" | "motion" | "help" | "lang" | "update" | "overlay" | "autostart" | "saves" | "health" | "battery" | "clips" | "msi" | "tasks" | "sgdb" | "retro"; label: string; value: string; action: string | null; warn?: boolean };

  const PREFS: [Pref, () => string][] = [
    ["trailer", () => tr("Trailer auf der Spielseite", "Trailers on the game page")],
    ["sound", () => tr("Töne in der Bibliothek", "Sounds in the library")],
    ["rumble", () => tr("Vibration", "Vibration")],
    ["light", () => tr("Stick-Licht in der Farbe des Spiels", "Stick light in the colour of the game")],
  ];
  const GROUPS: [() => string, Row["id"][]][] = [
    [() => "Launcher", ["update", "help", "lang", "autostart", "setup", "report"]],
    [() => tr("Ton und Bild", "Look and sound"), ["theme", "background", "motion", "trailer", "sound", "rumble", "light"]],
    [() => tr("Im Spiel", "In games"), ["quickkey", "overlay", "clips", "retro"]],
    [() => tr("Akku", "Battery"), ["battery", "health"]],
    [() => "System", ["saves", "msi", "tasks", "sgdb"]],
  ];
  const groups = $derived(GROUPS.map(([title, ids]) => ({ title: title(), rows: rows.filter((r) => ids.includes(r.id)) })).filter((g) => g.rows.length));

  const rows: Row[] = $derived.by(() => {
    if (!s) return [];
    const tasksOk = s.tasks.filter(([, ok]) => ok).length;
    const all: Row[] = [
      { id: "update", label: "Version", value: update ? tr(`${s.version}, Update ${update} bereit`, `${s.version}, update ${update} ready`) : s.version, action: update ? tr("Update installieren", "Install update") : tr("Nach Updates suchen", "Check for updates") },
      { id: "help", label: tr("Tastenkürzel", "Shortcuts"), value: "", action: tr("Anzeigen", "Show") },
      { id: "lang", label: "Sprache / Language", value: tr("Deutsch", "English"), action: tr("English", "Deutsch") },
      ...PREFS.map(([id, label]): Row => ({ id, label: label(), value: prefs[id] ? tr("An", "On") : tr("Aus", "Off"), action: prefs[id] ? tr("Ausschalten", "Turn off") : tr("Einschalten", "Turn on") })),
      { id: "setup", label: tr("Einrichtung", "Setup"), value: "", action: tr("Noch einmal zeigen", "Show again") },
      { id: "report", label: tr("Fehlerbericht", "Bug report"), value: tr("ohne Namen und Schlüssel", "without names and keys"), action: tr("Erstellen", "Create") },
      { id: "theme", label: tr("Farben", "Colours"), value: themeName(look.theme), action: tr("Wechseln", "Change") },
      { id: "background", label: tr("Hintergrund", "Background"), value: look.own ? tr("Eigenes Bild", "Own picture") : tr("Bild des Spiels", "Picture of the game"), action: tr("Wechseln", "Change") },
      { id: "motion", label: tr("Animationen", "Animations"), value: motion.on ? tr("An", "On") : tr("Aus", "Off"), action: motion.on ? tr("Ausschalten", "Turn off") : tr("Einschalten", "Turn on") },
      { id: "quickkey", label: tr("Rechte Taste (Quick Settings)", "Right key (Quick Settings)"), value: s.quick_key ? tr("Claw-Schnellmenü", "Claw quick menu") : tr("MSI-Menü", "MSI menu"), action: s.quick_key ? tr("Auf MSI-Menü stellen", "Switch to the MSI menu") : tr("Auf Claw-Schnellmenü stellen", "Switch to the Claw quick menu") },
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
        label: tr("Hilfsaufgaben mit Adminrechten", "Helper tasks with admin rights"),
        value: tasksOk === s.tasks.length ? tr(`${tasksOk} von ${s.tasks.length} eingerichtet`, `${tasksOk} of ${s.tasks.length} set up`) : tr(`${tasksOk} von ${s.tasks.length}: Installer erneut ausführen`, `${tasksOk} of ${s.tasks.length}: run the installer again`),
        action: null,
        warn: tasksOk < s.tasks.length,
      },
      { id: "retro", label: "RetroAchievements", value: retro ? tr(`Verbunden als ${retro}`, `Connected as ${retro}`) : tr("Nicht verbunden", "Not connected"), action: retro ? tr("Trennen", "Disconnect") : tr("Verbinden", "Connect") },
      { id: "sgdb", label: tr("SteamGridDB-Schlüssel (Cover-Suche)", "SteamGridDB key (cover search)"), value: s.sgdb_key ? tr("Hinterlegt", "Saved") : tr("Fehlt", "Missing"), action: s.sgdb_key ? tr("Entfernen", "Remove") : tr("Eintragen", "Enter") },
    ];
    return GROUPS.flatMap(([, ids]) => ids.map((id) => all.find((r) => r.id === id)!)).filter((r) => device.supported || (r.id !== "battery" && r.id !== "msi" && r.id !== "quickkey" && r.id !== "light"));
  });

  function next(l: number) {
    return LIMITS[(LIMITS.indexOf(l) + 1) % LIMITS.length] ?? 80;
  }

  async function load() {
    retroUser().then((u) => (retro = u)).catch(() => {});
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
      } else if (row.id === "sgdb") {
        await setSgdbKey("");
        status = tr("SteamGridDB-Schlüssel entfernt", "SteamGridDB key removed");
      } else if (row.id === "report") {
        const file = await makeReport();
        await openUrl("https://github.com/Pyresoul/claw-launcher/issues/new?title=Bug");
        status = tr(`Gespeichert: ${file}. Lies ihn durch und häng ihn auf GitHub an`, `Saved: ${file}. Read it and attach it on GitHub`);
      } else if (row.id === "quickkey") {
        await setQuickKey(!s!.quick_key);
        status = s!.quick_key ? tr("Rechte Taste öffnet das MSI-Menü", "The right key opens the MSI menu") : tr("Rechte Taste öffnet das Claw-Schnellmenü", "The right key opens the Claw quick menu");
      } else if (row.id === "retro") {
        retro = await retroConnect("", "");
        status = tr("RetroAchievements getrennt", "RetroAchievements disconnected");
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

  async function connect() {
    busy = true;
    status = tr("Prüfe das Konto …", "Checking the account …");
    try {
      if (form === "sgdb") {
        await setSgdbKey(key);
        s = { ...s!, sgdb_key: true };
      } else retro = await retroConnect(user, key);
      form = false;
      key = "";
      status = tr("Verbunden", "Connected");
    } catch (err) {
      status = errText(err);
    } finally {
      busy = false;
    }
  }

  /** Pad input while the settings are open (called by the page). */
  export function handle(e: PadEvent) {
    if (busy) {
      if (e === "back") onclose(); // the running action goes on
      return;
    }
    if (help) {
      if (e === "back" || e === "confirm") help = false;
      return;
    }
    if (form) {
      if (e === "back") {
        form = false;
        key = "";
        status = "";
      } else if (e === "confirm") {
        if ((form === "sgdb" || user.trim()) && key.trim()) connect();
        else userField?.focus();
      }
      return;
    }
    if (e === "back" || e === "menu") return onclose();
    if (!rows.length) return; // still loading
    if (e === "up") focus = Math.max(0, focus - 1);
    else if (e === "down") focus = Math.min(rows.length - 1, focus + 1);
    else if (e === "confirm" && rows[focus]?.id === "help") help = true;
    else if (e === "confirm" && rows[focus]?.id === "setup") onsetup();
    else if (e === "confirm" && rows[focus]?.id === "theme") setTheme(THEMES[(THEMES.indexOf(look.theme) + 1) % THEMES.length]);
    else if (e === "confirm" && rows[focus]?.id === "background")
      setOwnBackground(!look.own).then((ok) => (status = ok ? "" : tr("Lege ein Bild namens hintergrund.jpg in den Ordner Bilder\\Claw Launcher", "Put a picture named background.jpg in the folder Pictures\\Claw Launcher")));
    else if (e === "confirm" && ((rows[focus]?.id === "retro" && !retro) || (rows[focus]?.id === "sgdb" && !s?.sgdb_key))) {
      form = rows[focus].id as "retro" | "sgdb";
      status = "";
    } else if (e === "confirm" && rows[focus]?.id === "lang") setLang(i18n.lang === "de" ? "en" : "de");
    else if (e === "confirm" && PREFS.some(([id]) => id === rows[focus]?.id)) setPref(rows[focus].id as Pref, !prefs[rows[focus].id as Pref]).then((err) => (status = err));
    else if (e === "confirm" && rows[focus]?.id === "motion") setMotion(!motion.on);
    else if (e === "confirm" && rows[focus]?.action) act(rows[focus]);
  }

  $effect(() => {
    if (help) return; // closing the help brings the focused row back into view
    document.getElementById(`set-${focus}`)?.scrollIntoView({ block: "nearest" });
  });

  onMount(load);
</script>

<h1>{form ? (form === "sgdb" ? "SteamGridDB" : "RetroAchievements") : help ? tr("Tastenkürzel", "Shortcuts") : tr("Einstellungen", "Settings")}</h1>
<section class="settings">
  {#if !s}
    <p class="page-empty">{tr("Einstellungen werden geladen …", "Loading settings …")}</p>
  {:else if form === "sgdb"}
    <div class="form">
      <p>{tr("Für die große Cover-Auswahl. Den kostenlosen Schlüssel findest du auf steamgriddb.com unter Preferences, API. Er wird nur auf diesem Gerät gespeichert.", "For the large choice of covers. You find the free key on steamgriddb.com under Preferences, API. It is only stored on this device.")}</p>
      <label>{tr("API-Schlüssel", "API key")}<input bind:this={userField} type="password" bind:value={key} autocomplete="off" /></label>
      <p>{tr("Zum Tippen das Feld berühren, dann öffnet sich die Windows-Tastatur.", "Touch the field to type with the Windows keyboard.")}</p>
    </div>
  {:else if form}
    <div class="form">
      <p>{tr("Zeigt deinen Fortschritt bei Retro-Spielen. Den Web-API-Schlüssel findest du auf retroachievements.org in den Einstellungen unter „Authentication“. Er wird nur auf diesem Gerät gespeichert.", "Shows your progress in retro games. You find the web API key on retroachievements.org in the settings under “Authentication”. It is only stored on this device.")}</p>
      <label>{tr("Benutzername", "User name")}<input bind:this={userField} bind:value={user} autocomplete="off" spellcheck="false" /></label>
      <label>{tr("Web-API-Schlüssel", "Web API key")}<input type="password" bind:value={key} autocomplete="off" /></label>
      <p>{tr("Zum Tippen ein Feld berühren, dann öffnet sich die Windows-Tastatur. Erfolge freischalten: zusätzlich im Emulator selbst anmelden, zum Beispiel in DuckStation oder PCSX2.", "Touch a field to type with the Windows keyboard. To unlock achievements, also sign in inside the emulator, for example in DuckStation or PCSX2.")}</p>
    </div>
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
    </div>
  {:else}
    {#each groups as g (g.title)}
      <h2>{g.title}</h2>
      <ul>
        {#each g.rows as r (r.id)}
          {@const i = rows.indexOf(r)}
          <li id="set-{i}" class:focus={i === focus} class:warn={r.warn}>
            <span class="label">{r.label}</span>
            <span class="value">{r.value}</span>
          </li>
        {/each}
      </ul>
    {/each}
  {/if}
</section>
<footer>
  <p class="status" aria-live="polite">{status}</p>
  <div class="keys-hint">
    {#if form}<span><b>A</b>{tr("Verbinden", "Connect")}</span>{:else if !help && rows[focus]?.action}<span><b>A</b>{rows[focus].action}</span>{/if}
    <span><b>B</b>{tr("Zurück", "Back")}</span>
  </div>
</footer>

<style>
  h1 { margin: 0; font-size: 2.75rem; font-weight: 600; line-height: 1.15; letter-spacing: -0.02em; }
  .form { max-width: 40rem; padding-top: 1.5rem; display: grid; gap: 1.5rem; }
  .form p { margin: 0; font-size: 1.125rem; line-height: 1.5; color: var(--ink-2); }
  label { display: grid; gap: 0.5rem; font-size: 1.0625rem; font-weight: 600; }
  input { font: inherit; font-size: 1.25rem; font-weight: 400; color: var(--ink); background: var(--fill); border: 1px solid var(--line); border-radius: 0.75rem; padding: 0.75rem 1rem; user-select: text; }
  input:focus { outline: 0.1875rem solid var(--focus); outline-offset: 0; }
  .settings {
    margin: 0.5rem -1.25rem 0; padding: 0 1.25rem 1.5rem; flex: 1; min-height: 0; overflow-y: auto; scrollbar-width: none; scroll-padding: 3.5rem 0 1.5rem;
    mask-image: linear-gradient(180deg, transparent 0, #000 1rem, #000 calc(100% - 1.5rem), transparent 100%);
  }
  h2 { margin: 1.75rem 0 0.5rem; font-size: 1.125rem; font-weight: 600; color: var(--ink-2); }
  h2:first-child { margin-top: 1rem; }
  ul { list-style: none; margin: 0; padding: 0; border-radius: 1rem; background: var(--fill); }
  li { display: flex; align-items: baseline; justify-content: space-between; gap: 2rem; padding: 0.9375rem 1.5rem; border-radius: 1rem; position: relative; }
  li + li::before { content: ""; position: absolute; top: 0; left: 1.5rem; right: 1.5rem; height: 1px; background: var(--line); }
  li.focus::before, li.focus + li::before { opacity: 0; }
  .label { font-size: 1.1875rem; font-weight: 600; white-space: nowrap; }
  .value { font-size: 1.0625rem; color: var(--ink-2); text-align: right; font-variant-numeric: tabular-nums; }
  li.warn .value { color: var(--warn); }
  li.focus { background: var(--focus); color: var(--on-focus); }
  li.focus .value { color: var(--on-focus-2); }
  li.focus.warn .value { color: #a3260f; }
  footer { display: flex; align-items: center; justify-content: space-between; gap: 2rem; height: 4rem; flex-shrink: 0; font-size: 1.0625rem; }
  .status { margin: 0; color: var(--ink-2); }
  .help { columns: 2; column-gap: 4rem; padding-top: 1rem; }
  .help section { break-inside: avoid; margin-bottom: 1.75rem; }
  .help h2 { margin: 0 0 0.5rem; font-size: 1.25rem; color: var(--ink); }
  .help dl { margin: 0; }
  .help dl div { display: grid; grid-template-columns: 12rem 1fr; gap: 1rem; padding: 0.4375rem 0; font-size: 1.0625rem; }
  .help dt { font-weight: 600; }
  .help dd { margin: 0; color: var(--ink-2); }
</style>
