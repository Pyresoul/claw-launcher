<script lang="ts">
  import { onMount } from "svelte";
  import { setAutostart, setQuickKey, settingsState, type PadEvent } from "./api";
  import { device } from "./device.svelte";
  import { errText, i18n, setLang, tr } from "./i18n.svelte";
  import { prefs, setPref } from "./prefs.svelte";
  import { look, setTheme, THEMES, themeName } from "./theme.svelte";

  let { onclose }: { onclose: () => void } = $props();

  let step = $state(0);
  let focus = $state(0);
  let error = $state("");
  let quickKey = $state(false);
  let autostart = $state(true);

  type Choice = { label: string; hint?: string; on: boolean; pick: () => unknown };
  type Step = { title: string; text: string; choices: Choice[] };
  const steps: Step[] = $derived([
    {
      title: "Sprache / Language",
      text: tr("Mit dem Steuerkreuz wählen, A bestätigt.", "Choose with the D-pad, A confirms."),
      choices: [
        { label: "Deutsch", on: i18n.lang === "de", pick: () => setLang("de") },
        { label: "English", on: i18n.lang === "en", pick: () => setLang("en") },
      ],
    },
    {
      title: tr("Farben", "Colours"),
      text: tr("Lässt sich später in den Einstellungen ändern, wie alles hier.", "You can change this later in the settings, like everything here."),
      choices: THEMES.map((t) => ({ label: themeName(t), on: look.theme === t, pick: () => setTheme(t) })),
    },
    ...(device.supported
      ? [
          {
            title: tr("Rechte MSI-Taste", "Right MSI key"),
            text: tr("Was soll die Taste rechts neben dem Bildschirm öffnen?", "What should the key to the right of the screen open?"),
            choices: [
              { label: tr("Claw-Schnellmenü", "Claw quick menu"), hint: tr("Watt, FPS und Lüfter im Spiel. Die linke Taste wechselt dann zwischen Spiel und Bibliothek", "Watts, FPS and fan in games. The left key then switches between game and library"), on: quickKey, pick: () => setQuickKey(true).then(() => (quickKey = true)) },
              { label: tr("MSI-Menü", "MSI menu"), hint: tr("Wie bisher. Das Claw-Schnellmenü liegt auf der linken Taste", "As before. The Claw quick menu is on the left key"), on: !quickKey, pick: () => setQuickKey(false).then(() => (quickKey = false)) },
            ],
          },
        ]
      : []),
    {
      title: tr("Töne und Vibration", "Sounds and vibration"),
      text: tr("Leise Klicks beim Navigieren und ein kurzes Rütteln beim Start.", "Quiet clicks while navigating and a short rumble at launch."),
      choices: [
        { label: tr("Beides an", "Both on"), on: prefs.sound && prefs.rumble, pick: () => { setPref("sound", true); setPref("rumble", true); } },
        { label: tr("Nur Vibration", "Vibration only"), on: !prefs.sound && prefs.rumble, pick: () => { setPref("sound", false); setPref("rumble", true); } },
        { label: tr("Beides aus", "Both off"), on: !prefs.sound && !prefs.rumble, pick: () => { setPref("sound", false); setPref("rumble", false); } },
      ],
    },
    {
      title: tr("Mit Windows starten?", "Start with Windows?"),
      text: tr("Dann ist der Launcher gleich nach dem Einschalten da.", "The launcher is there right after switching on."),
      choices: [
        { label: tr("Ja", "Yes"), on: autostart, pick: () => setAutostart(true).then(() => (autostart = true)) },
        { label: tr("Nein", "No"), on: !autostart, pick: () => setAutostart(false).then(() => (autostart = false)) },
      ],
    },
    {
      title: tr("Fertig", "All set"),
      text: tr("Gut zu wissen: Die Menü-Taste öffnet die Einstellungen, dort stehen auch alle Tastenkürzel. Für die große Cover-Auswahl brauchst du einen kostenlosen SteamGridDB-Schlüssel, einzutragen unter Einstellungen, System.", "Good to know: the Menu button opens the settings, where all shortcuts are listed too. The large choice of covers needs a free SteamGridDB key, to be entered under Settings, System."),
      choices: [{ label: tr("Los geht's", "Let's go"), on: false, pick: onclose }],
    },
  ]);
  const now = $derived(steps[step]);

  function go(to: number) {
    step = Math.max(0, Math.min(steps.length - 1, to));
    focus = Math.max(0, steps[step].choices.findIndex((c) => c.on));
    error = "";
  }

  /** Pad input while the setup is open. */
  export async function handle(e: PadEvent) {
    if (e === "up" || e === "left") focus = Math.max(0, focus - 1);
    else if (e === "down" || e === "right") focus = Math.min(now.choices.length - 1, focus + 1);
    else if (e === "back") go(step - 1);
    else if (e === "menu") onclose();
    else if (e === "confirm") {
      const last = step === steps.length - 1;
      try {
        await now.choices[focus].pick();
        if (!last) go(step + 1);
      } catch (err) {
        error = errText(err);
      }
    }
  }

  onMount(() => {
    focus = Math.max(0, now.choices.findIndex((c) => c.on));
    settingsState().then((s) => {
      quickKey = s.quick_key;
      autostart = s.autostart;
    }).catch(() => {});
  });
</script>

<div class="sheet welcome" role="dialog" aria-label={tr("Einrichtung", "Setup")}>
  {#key step}
    <div class="page">
      <h1>{now.title}</h1>
      <p>{now.text}</p>
      <ul>
        {#each now.choices as c, i}
          <li class:on={i === focus}><b>{c.label}</b>{#if c.hint}<small>{c.hint}</small>{/if}</li>
        {/each}
      </ul>
      {#if error}<p class="error">{error}</p>{/if}
    </div>
  {/key}
  <footer>
    <div class="steps" aria-hidden="true">{#each steps as _, i}<i class:on={i <= step}></i>{/each}</div>
    <div class="keys-hint"><span><b>A</b>{tr("Weiter", "Next")}</span>{#if step > 0}<span><b>B</b>{tr("Zurück", "Back")}</span>{/if}</div>
  </footer>
</div>

<style>
  .welcome { z-index: 5; }
  .page { flex: 1; display: flex; flex-direction: column; justify-content: center; max-width: 44rem; animation: rise 320ms var(--ease); }
  @keyframes rise { from { opacity: 0; transform: translateX(2rem); } }
  h1 { margin: 0; font-size: 3.25rem; font-weight: 600; line-height: 1.1; letter-spacing: -0.03em; }
  p { margin: 1rem 0 0; font-size: 1.25rem; line-height: 1.5; color: var(--ink-2); }
  ul { list-style: none; margin: 2rem -1.25rem 0; padding: 0; }
  li { padding: 0.8125rem 1.25rem; border-radius: 1rem; display: grid; gap: 0.25rem; }
  li b { font-size: 1.3125rem; font-weight: 600; }
  li small { font-size: 1.0625rem; line-height: 1.4; color: var(--ink-2); }
  li.on { background: var(--focus); color: var(--on-focus); }
  li.on small { color: var(--on-focus-2); }
  .error { color: var(--warn); }
  footer { height: 5rem; flex-shrink: 0; display: flex; align-items: center; justify-content: space-between; font-size: 1.0625rem; }
  .steps { display: flex; gap: 0.5rem; }
  .steps i { width: 2.5rem; height: 0.25rem; border-radius: 999px; background: var(--fill-2); transition: background 300ms ease-out; }
  .steps i.on { background: var(--focus); }
</style>
