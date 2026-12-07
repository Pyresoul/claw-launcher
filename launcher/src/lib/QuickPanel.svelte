<script lang="ts">
  import { onMount } from "svelte";
  import {
    getArt, imageUrl, onQuickOpen, onQuickPad, quickApply, quickApplyFan, quickApplyFps, quickApplyHz, quickClose, quickEndGame,
    quickLibrary, quickSetAutotdp, quickSetGoal, setFreeze, setRadio, quickSetOverlay, quickState, quickSystem, setBrightness, setVolume, type PadEvent, type QuickState, type SystemState,
  } from "./api";
  import { device } from "./device.svelte";
  import { motion } from "./motion.svelte";
  import { errText, locale, tr } from "./i18n.svelte";
  import { PROFILE_OPTIONS, profileLabel, sameProfile, type Profile } from "./profile";
  import { FAN_OPTIONS, FPS_OPTIONS, fanLabel, fpsLabel, quickStep, type FanLevel } from "./quick";

  type Switch = "freeze" | "autotdp" | "overlay" | "wlan" | "bluetooth";
  type Item =
    | { kind: "slider"; what: "brightness" | "volume" }
    | { kind: "profile"; p: Profile }
    | { kind: "fps"; f: number }
    | { kind: "hz"; hz: number }
    | { kind: "fan"; l: FanLevel }
    | { kind: "goal"; h: number }
    | { kind: "switch"; what: Switch }
    | { kind: "end" };
  /** title and current value head a group; a row without title continues it. */
  type Row = { title?: string; value?: string; items: Item[] };

  let game = $state<QuickState | null>(null);
  let sys = $state<SystemState>({ brightness: null, volume: null, battery: null, wlan: null, bluetooth: null });
  let focus = $state(0);
  let busy = $state(false);
  let armed = $state(false); // "Spiel beenden" asks for a second A
  let status = $state("");
  let logo = $state<string | null>(null);
  let hero = $state<string | null>(null);
  let now = $state(new Date());

  const modeHint = (p: "default" | "auto" | "endurance") => ({ default: tr("Lässt die MSI-Einstellung, wie sie ist", "Keeps the MSI setting"), auto: tr("MSI KI-Engine regelt selbst", "Controlled by the MSI AI Engine"), endurance: tr("MSI-Modus Laufzeit", "MSI Endurance mode") })[p];
  const fanHint = (l: FanLevel) => ({ standard: tr("Lüfterkurve von MSI", "MSI fan curve"), quiet: tr("Leiser, dafür wärmer", "Quieter but warmer"), cool: tr("Mehr Kühlung, dafür lauter", "More cooling but louder") })[l];
  const modes = PROFILE_OPTIONS.filter((p) => typeof p !== "object");
  const watts = PROFILE_OPTIONS.filter((p) => typeof p === "object");

  const layout: Row[] = $derived.by(() => {
    const rows: Row[] = [];
    if (sys.brightness !== null) rows.push({ items: [{ kind: "slider", what: "brightness" }] });
    if (sys.volume !== null) rows.push({ items: [{ kind: "slider", what: "volume" }] });
    if (game && device.supported) {
      rows.push(
        {
          title: game.on_ac ? tr("Leistung am Netzteil", "Power when plugged in") : tr("Leistung am Akku", "Power on battery"),
          value: game.goal && !game.on_ac ? tr("Akku-Ziel", "Battery goal") : game.autotdp ? "Auto-TDP" : profileLabel(game.profile),
          items: modes.map((p) => ({ kind: "profile", p })),
        },
        { items: watts.map((p) => ({ kind: "profile", p })) },
      );
    }
    if (game) rows.push({ title: tr("FPS-Limit", "FPS limit"), value: fpsLabel(game.fps), items: FPS_OPTIONS.map((f) => ({ kind: "fps", f })) });
    if (game && game.hz_options.length > 1) {
      rows.push({ title: tr("Bildwiederholrate", "Refresh rate"), value: game.hz ? `${game.hz} Hz` : "Standard", items: [0, ...game.hz_options].map((hz) => ({ kind: "hz", hz })) });
    }
    if (game && device.supported) rows.push({ title: tr("Lüfter", "Fan"), value: fanLabel(game.fan), items: FAN_OPTIONS.map((l) => ({ kind: "fan", l })) });
    if (game && device.supported && !game.on_ac) rows.push({ title: tr("Akku soll noch reichen", "Battery should last"), value: game.goal ? `${game.goal} h` : tr("Aus", "Off"), items: [0, 2, 3, 4, 5].map((h) => ({ kind: "goal", h })) });
    const switches: Switch[] = !game ? [] : device.supported ? ["autotdp", "overlay"] : ["overlay"];
    if (game && game.freeze !== null) switches.push("freeze");
    for (const w of ["wlan", "bluetooth"] as const) if (sys[w] !== null) switches.push(w);
    for (const what of switches) rows.push({ items: [{ kind: "switch", what }] });
    if (game) rows.push({ items: [{ kind: "end" }] });
    return rows;
  });
  const items = $derived(layout.flatMap((r) => r.items));
  const rowLens = $derived(layout.map((r) => r.items.length));
  const starts = $derived(layout.map((_, i) => rowLens.slice(0, i).reduce((a, b) => a + b, 0)));

  const switchOn = (what: Switch) => (what === "wlan" || what === "bluetooth" ? sys[what] === true : game![what] === true);
  const switchName = (what: Switch) => ({ freeze: tr("In der Bibliothek einfrieren", "Freeze in the library"), autotdp: "Auto-TDP", overlay: "Overlay", wlan: tr("WLAN", "Wi-Fi"), bluetooth: "Bluetooth" })[what];

  /** One choice in a segmented row. */
  function choice(it: Item): { text: string; current: boolean } {
    const g = game!;
    switch (it.kind) {
      case "profile":
        return { text: typeof it.p === "object" ? String(it.p.manual) : profileLabel(it.p), current: !g.autotdp && !(g.goal && !g.on_ac) && sameProfile(it.p, g.profile) };
      case "fps":
        return { text: it.f === 0 ? tr("Aus", "Off") : String(it.f), current: it.f === g.fps };
      case "hz":
        return { text: it.hz === 0 ? "Std." : String(it.hz), current: it.hz === g.hz };
      case "goal":
        return { text: it.h ? `${it.h} h` : tr("Aus", "Off"), current: it.h === g.goal };
      case "fan":
        return { text: fanLabel(it.l), current: it.l === g.fan };
      default:
        return { text: "", current: false };
    }
  }

  /** Explains the focused choice until an action reports its result. */
  const help = $derived.by(() => {
    const it = items[focus];
    if (!it) return "";
    switch (it.kind) {
      case "profile":
        return typeof it.p === "object" ? tr(`Feste Leistung, ${it.p.manual} W`, `Fixed power, ${it.p.manual} W`) : modeHint(it.p);
      case "fps":
        return it.f === 0 ? tr("Kein FPS-Limit", "No FPS limit") : tr(`Höchstens ${it.f} FPS`, `At most ${it.f} FPS`);
      case "hz":
        return it.hz === 0 ? tr("Einstellung von Windows", "Windows setting") : `${it.hz} Hz`;
      case "goal":
        return it.h ? tr("Regelt Leistung und notfalls FPS", "Adjusts the power and, if needed, the FPS") : tr("Kein Akku-Ziel", "No battery goal");
      case "fan":
        return fanHint(it.l);
      case "switch":
        if (it.what === "autotdp") return tr(`Regelt die Leistung auf ${game?.fps || 60} FPS`, `Adjusts the power for ${game?.fps || 60} FPS`);
        if (it.what === "freeze") return tr("Das Spiel wartet, solange die Bibliothek offen ist", "The game waits while the library is open");
        return it.what === "overlay" ? tr("FPS, CPU und Akku im Spiel", "FPS, CPU and battery in games") : "";
      case "end":
        return tr("Beendet das Spiel ohne Speichern", "Ends the game without saving");
      default:
        return tr("Links und rechts ändern den Wert", "Left and right change the value");
    }
  });

  const time = $derived(now.toLocaleTimeString(locale(), { hour: "2-digit", minute: "2-digit" }));
  const battery = $derived.by(() => {
    const b = sys.battery;
    if (!b) return null;
    if (b.charging) return `${b.percent} % ${tr("lädt", "charging")}`;
    if (b.minutes === null) return `${b.percent} %`;
    const left = `${Math.floor(b.minutes / 60)}:${String(b.minutes % 60).padStart(2, "0")} h`;
    return tr(`${b.percent} % noch ${left}`, `${b.percent} % ${left} left`);
  });

  async function refreshSystem() {
    now = new Date();
    sys = await quickSystem().catch(() => sys);
  }

  async function load() {
    status = "";
    armed = false;
    [game] = await Promise.all([quickState().catch(() => null), refreshSystem()]);
    const art = game ? await getArt(game.id).catch(() => null) : null;
    logo = imageUrl(art?.logo ?? null);
    hero = imageUrl(art?.hero ?? art?.cover ?? null);
    const current = items.findIndex((it) => it.kind === "profile" && game && sameProfile(it.p, game.profile));
    focus = Math.max(0, current);
    scrollFocus();
  }

  /** The rows slide in from the screen edge, one after the other. */
  function slideIn() {
    if (!motion.on) return;
    document.querySelectorAll(".panel > *").forEach((el, i) =>
      el.animate([{ opacity: 0, transform: "translateX(-2.5em)" }, { opacity: 1, transform: "none" }], { duration: 320, delay: i * 16, fill: "backwards", easing: "cubic-bezier(0.2, 0.8, 0.2, 1)" }),
    );
  }

  function scrollFocus() {
    queueMicrotask(() => document.getElementById(`q-${focus}`)?.scrollIntoView({ block: "nearest" }));
  }

  async function slide(what: "brightness" | "volume", delta: number) {
    const value = Math.max(0, Math.min(100, Math.round(((sys[what] ?? 0) + delta) / 10) * 10));
    sys = { ...sys, [what]: value };
    await (what === "brightness" ? setBrightness(value) : setVolume(value)).catch((err) => (status = errText(err)));
  }

  async function apply(it: Item) {
    const g = game!;
    if (it.kind === "profile") {
      await quickApply(it.p);
      game = { ...g, profile: it.p, autotdp: false, goal: 0 }; // a fixed profile ends Auto-TDP (backend)
      return g.on_ac
        ? tr(`${profileLabel(it.p)} aktiv und für dieses Spiel am Netzteil gespeichert`, `${profileLabel(it.p)} active and saved for this game when plugged in`)
        : tr(`${profileLabel(it.p)} aktiv und für dieses Spiel am Akku gespeichert`, `${profileLabel(it.p)} active and saved for this game on battery`);
    }
    if (it.kind === "fps") {
      await quickApplyFps(it.f);
      game = { ...g, fps: it.f };
      return it.f === 0 ? tr("FPS-Limit aus und gespeichert", "FPS limit off and saved") : `${fpsLabel(it.f)} ${tr("aktiv und für dieses Spiel gespeichert", "active and saved for this game")}`;
    }
    if (it.kind === "hz") {
      await quickApplyHz(it.hz);
      game = { ...g, hz: it.hz };
      return it.hz === 0 ? tr("Bildwiederholrate auf Standard und gespeichert", "Refresh rate set to standard and saved") : `${it.hz} Hz ${tr("aktiv und für dieses Spiel gespeichert", "active and saved for this game")}`;
    }
    if (it.kind === "switch") {
      const on = !switchOn(it.what);
      if (it.what === "wlan" || it.what === "bluetooth") {
        await setRadio(it.what, on);
        sys = { ...sys, [it.what]: on };
        return `${switchName(it.what)} ${on ? tr("an", "on") : tr("aus", "off")}`;
      }
      if (it.what === "overlay") {
        await quickSetOverlay(on);
        game = { ...g, overlay: on };
        return on ? tr("Overlay an", "Overlay on") : tr("Overlay aus", "Overlay off");
      }
      if (it.what === "freeze") {
        await setFreeze(g.id, on);
        game = { ...g, freeze: on };
        return on ? tr("Einfrieren an, für dieses Spiel gespeichert", "Freezing on, saved for this game") : tr("Einfrieren aus, für dieses Spiel gespeichert", "Freezing off, saved for this game");
      }
      await quickSetAutotdp(on);
      game = { ...g, autotdp: on, goal: on ? 0 : g.goal };
      return on ? tr(`Auto-TDP an: Ziel ${g.fps || 60} FPS, für dieses Spiel gespeichert`, `Auto TDP on: target ${g.fps || 60} FPS, saved for this game`) : tr("Auto-TDP aus", "Auto TDP off");
    }
    if (it.kind === "goal") {
      await quickSetGoal(it.h);
      game = { ...g, goal: it.h, autotdp: it.h ? false : g.autotdp };
      return it.h ? tr(`Akku soll noch ${it.h} Stunden reichen`, `Battery should last ${it.h} more hours`) : tr("Akku-Ziel aus", "Battery goal off");
    }
    if (it.kind === "fan") {
      await quickApplyFan(it.l);
      game = { ...g, fan: it.l };
      return it.l === "standard" ? tr("Lüfter auf Standard und gespeichert", "Fan set to standard and saved") : `${tr("Lüfter", "Fan")} ${fanLabel(it.l)} ${tr("aktiv und für dieses Spiel gespeichert", "active and saved for this game")}`;
    }
    if (it.kind === "end") {
      if (!armed) {
        armed = true;
        return tr("Nochmal A drücken: Das Spiel wird ohne Speichern beendet", "Press A again: the game ends without saving");
      }
      await quickEndGame();
      return tr("Spiel wird beendet …", "Ending the game …");
    }
    return "";
  }

  async function handle(e: PadEvent) {
    if (busy || !items.length) {
      if (e === "back") await quickClose();
      return;
    }
    const step = quickStep(focus, e, rowLens);
    if (step.focus !== focus) {
      armed = false;
      status = ""; // back to the help line
    }
    focus = step.focus;
    scrollFocus();
    const it = items[focus];
    if (step.action === "close") await quickClose();
    else if (step.action === "library") await quickLibrary();
    else if ((step.action === "dec" || step.action === "inc") && it?.kind === "slider") await slide(it.what, step.action === "dec" ? -10 : 10);
    else if (step.action === "apply" && it && it.kind !== "slider") {
      busy = true;
      status = it.kind === "end" && !armed ? "" : tr("Wird angewendet …", "Applying …");
      try {
        status = await apply(it);
      } catch (err) {
        armed = false;
        status = errText(err);
      } finally {
        busy = false;
      }
    }
  }

  const KEYS: Record<string, PadEvent> = { ArrowUp: "up", ArrowDown: "down", ArrowLeft: "left", ArrowRight: "right", Enter: "confirm", Escape: "back", "/": "search" };
  function onKey(ev: KeyboardEvent) {
    const mapped = KEYS[ev.key];
    if (mapped) {
      ev.preventDefault();
      handle(mapped);
    }
  }

  onMount(() => {
    load();
    const unlisten = [onQuickPad(handle), onQuickOpen(() => {
      slideIn();
      load();
    })];
    const timer = setInterval(() => !document.hidden && refreshSystem(), 15000);
    return () => {
      clearInterval(timer);
      unlisten.forEach((u) => u.then((f) => f()));
    };
  });
</script>

<svelte:window onkeydown={onKey} />

<div class="bg" aria-hidden="true" style:background-image={hero ? `url("${hero}")` : "none"}></div>
<div class="panel" role="dialog" aria-label={tr("Schnellmenü", "Quick menu")}>
  <div class="bar">
    <span>{time}</span>
    {#if battery}<span class:low={sys.battery && !sys.battery.charging && sys.battery.percent <= 20}>{battery}</span>{/if}
  </div>
  <header>
    {#if logo}
      <img class="logo" src={logo} alt={game?.title} />
    {:else}
      <h1>{game?.title ?? tr("Schnellmenü", "Quick menu")}</h1>
    {/if}
  </header>
  {#each layout as row, r}
    {@const first = row.items[0]}
    {@const i = starts[r]}
    {#if row.title}<h2>{row.title}<span>{row.value}</span></h2>{/if}
    {#if first.kind === "slider"}
      {@const v = sys[first.what] ?? 0}
      <div id="q-{i}" class="line slider" class:focus={i === focus}>
        <span class="name">{first.what === "brightness" ? tr("Helligkeit", "Brightness") : tr("Lautstärke", "Volume")}</span>
        <span class="track" aria-hidden="true"><span style:width="{v}%"></span></span>
        <span class="value">{v}</span>
      </div>
    {:else if first.kind === "switch"}
      {@const on = switchOn(first.what)}
      <div id="q-{i}" class="line" class:focus={i === focus} class:group={layout[r - 1]?.items[0].kind !== "switch"} role="switch" aria-checked={on} tabindex="-1">
        <span class="name">{switchName(first.what)}</span>
        <span class="switch" class:on aria-hidden="true"></span>
      </div>
    {:else if first.kind === "end"}
      <div id="q-{i}" class="line end" class:focus={i === focus} class:armed>
        <span class="name">{armed ? tr("Wirklich beenden? A bestätigt", "Really end it? A confirms") : tr("Spiel beenden", "End game")}</span>
      </div>
    {:else}
      <div class="segments">
        {#each row.items as it, k}
          {@const c = choice(it)}
          <span id="q-{i + k}" class:focus={i + k === focus} class:current={c.current}>{c.text}</span>
        {/each}
      </div>
    {/if}
  {/each}
  <footer>
    <p class="status" aria-live="polite">{status || help}</p>
    <div class="keys-hint"><span><b>A</b>{tr("Anwenden", "Apply")}</span><span><b>Y</b>{tr("Bibliothek", "Library")}</span><span><b>B</b>{tr("Zurück", "Back")}</span></div>
  </footer>
</div>

<style>
  /* The app sizes rem by the window width (100vw / 80); this narrow window sizes its own text in em. */
  .bg { position: fixed; inset: 0 0 auto; height: 11em; z-index: 0; background: var(--bg) center / cover; font-size: calc(100vw / 22.5); }
  .panel {
    font-size: calc(100vw / 22.5);
    position: fixed; inset: 0; z-index: 1; box-sizing: border-box; padding: 1em 1.25em 0; scroll-padding: 3em 0 6em;
    overflow-y: auto; scrollbar-width: none; display: flex; flex-direction: column;
    background: linear-gradient(180deg, rgb(from var(--bg) r g b / 0.55) 0, rgb(from var(--bg) r g b / 0.7) 5em, var(--bg) 11em);
  }
  .bar { display: flex; justify-content: space-between; font-size: 0.875em; font-weight: 600; font-variant-numeric: tabular-nums; }
  .bar .low { color: var(--warn); }
  header { display: flex; align-items: flex-end; min-height: 3.75em; margin: 0.375em 0; }
  .logo { max-width: 70%; max-height: 3.75em; object-fit: contain; object-position: left bottom; }
  h1 { margin: 0; font-size: 1.375em; font-weight: 600; line-height: 1.2; letter-spacing: -0.02em; text-wrap: balance; }
  h2 { display: flex; justify-content: space-between; margin: 0.75em 0 0.375em; font-size: 0.875em; font-weight: 400; color: var(--ink-2); }
  h2 span { font-weight: 600; color: var(--ink); font-variant-numeric: tabular-nums; }
  .segments { display: grid; grid-auto-flow: column; grid-auto-columns: 1fr; flex-shrink: 0; padding: 0.1875em; border-radius: 0.75em; background: var(--fill); }
  .segments + .segments { margin-top: 0.375em; }
  .segments span {
    display: grid; place-items: center; height: 2.25em; border-radius: 0.625em; white-space: nowrap; font-size: 0.9375em; color: var(--ink-2);
    font-variant-numeric: tabular-nums; transition: background 120ms ease-out;
  }
  .segments .current { background: var(--fill-2); color: var(--ink); font-weight: 600; }
  .line {
    display: flex; align-items: center; justify-content: space-between; gap: 0.875em; flex-shrink: 0; box-sizing: border-box;
    height: 2.25em; margin: 0 -0.625em; padding: 0 0.625em; border-radius: 0.75em; transition: background 120ms ease-out;
  }
  .line.group { margin-top: 0.625em; }
  .line .name { font-size: 0.9375em; font-weight: 600; }
  .slider .name { width: 5.5em; }
  .slider .value { width: 1.75em; text-align: right; font-size: 0.9375em; font-variant-numeric: tabular-nums; }
  .track { flex: 1; height: 0.3125em; border-radius: 999px; background: var(--fill-2); overflow: hidden; }
  .track span { display: block; height: 100%; border-radius: inherit; background: currentColor; transition: width 120ms ease-out; }
  .switch { position: relative; width: 2.375em; height: 1.375em; border-radius: 999px; background: var(--fill-2); transition: background 150ms ease-out; }
  .switch::after { content: ""; position: absolute; top: 0.1875em; left: 0.1875em; width: 1em; height: 1em; border-radius: 50%; background: var(--ink-2); transition: transform 150ms var(--ease); }
  .switch.on { background: var(--ink); }
  .switch.on::after { background: var(--on-focus); transform: translateX(1em); }
  .focus, .segments .focus { background: var(--focus); color: var(--on-focus); font-weight: 600; }
  .focus .track { background: rgba(15, 18, 24, 0.2); }
  .focus .switch { background: rgba(15, 18, 24, 0.25); }
  .focus .switch::after { background: #fff; }
  .focus .switch.on { background: var(--on-focus); }
  .end { margin-top: 0.375em; color: var(--warn); }
  .end.focus { background: #ffd0c7; color: #3a0d06; }
  .end.armed.focus { background: #ff8a76; }
  footer { position: sticky; bottom: 0; margin: auto -1.25em 0; padding: 0.5em 1.25em 0.875em; background: linear-gradient(0deg, var(--bg) 85%, transparent); }
  .status { margin: 0 0 0.5em; min-height: 1.4em; font-size: 0.875em; line-height: 1.4; color: var(--ink-2); }
  footer .keys-hint { font-size: 0.9375em; gap: 1.25em; }
</style>
