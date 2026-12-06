<script lang="ts">
  import { onMount } from "svelte";
  import {
    getArt, imageUrl, onQuickOpen, onQuickPad, quickApply, quickApplyFan, quickApplyFps, quickApplyHz, quickClose, quickEndGame,
    quickLibrary, quickSetAutotdp, setRadio, quickSetOverlay, quickState, quickSystem, setBrightness, setVolume, type PadEvent, type QuickState, type SystemState,
  } from "./api";
  import { device } from "./device.svelte";
  import { errText, locale, tr } from "./i18n.svelte";
  import { PROFILE_OPTIONS, profileLabel, sameProfile, type Profile } from "./profile";
  import { FAN_OPTIONS, FPS_OPTIONS, fanLabel, fpsLabel, quickStep, type FanLevel } from "./quick";

  type Item =
    | { kind: "slider"; what: "brightness" | "volume" }
    | { kind: "profile"; p: Profile }
    | { kind: "fps"; f: number }
    | { kind: "hz"; hz: number }
    | { kind: "fan"; l: FanLevel }
    | { kind: "toggle"; what: "autotdp" | "overlay"; on: boolean }
    | { kind: "radio"; what: "wlan" | "bluetooth" }
    | { kind: "end" };
  type Row = { title?: string; items: Item[] };

  let game = $state<QuickState | null>(null);
  let sys = $state<SystemState>({ brightness: null, volume: null, battery: null, wlan: null, bluetooth: null });
  let focus = $state(0);
  let busy = $state(false);
  let armed = $state(false); // "Spiel beenden" asks for a second A
  let status = $state("");
  let logo = $state<string | null>(null);
  let hero = $state<string | null>(null);
  let now = $state(new Date());

  const modeHint = (p: "default" | "auto" | "endurance") => ({ default: tr("MSI-Einstellung", "MSI setting"), auto: tr("KI-Engine", "AI Engine"), endurance: tr("MSI-Laufzeit", "Endurance") })[p];
  const fanHint = (l: FanLevel) => ({ standard: tr("MSI-Kurve", "MSI curve"), quiet: tr("leiser", "quieter"), cool: tr("mehr Kühlung", "more cooling") })[l];
  const modes = PROFILE_OPTIONS.filter((p) => typeof p !== "object");
  const watts = PROFILE_OPTIONS.filter((p) => typeof p === "object");

  const layout: Row[] = $derived.by(() => {
    if (!game) return [];
    const rows: Row[] = [];
    if (sys.brightness !== null) rows.push({ items: [{ kind: "slider", what: "brightness" }] });
    if (sys.volume !== null) rows.push({ items: [{ kind: "slider", what: "volume" }] });
    if (device.supported) rows.push(
      { title: game.on_ac ? tr("Leistung am Netzteil", "Power when plugged in") : tr("Leistung am Akku", "Power on battery"), items: modes.map((p) => ({ kind: "profile", p })) },
      { items: watts.slice(0, 4).map((p) => ({ kind: "profile", p })) },
      { items: watts.slice(4).map((p) => ({ kind: "profile", p })) },
    );
    rows.push({ title: tr("FPS-Limit", "FPS limit"), items: FPS_OPTIONS.map((f) => ({ kind: "fps", f })) });
    if (device.supported) rows.push({ title: "Auto-TDP", items: [false, true].map((on) => ({ kind: "toggle", what: "autotdp", on })) });
    if (game.hz_options.length > 1) rows.push({ title: tr("Bildwiederholrate", "Refresh rate"), items: [0, ...game.hz_options].map((hz) => ({ kind: "hz", hz })) });
    if (device.supported) rows.push({ title: tr("Lüfter", "Fan"), items: FAN_OPTIONS.map((l) => ({ kind: "fan", l })) });
    rows.push({ title: "Overlay", items: [false, true].map((on) => ({ kind: "toggle", what: "overlay", on })) });
    const radios = (["wlan", "bluetooth"] as const).filter((w) => sys[w] !== null).map((what): Item => ({ kind: "radio", what }));
    if (radios.length) rows.push({ title: tr("Funk", "Wireless"), items: radios });
    rows.push(
      { items: [{ kind: "end" }] },
    );
    return rows;
  });
  const items = $derived(layout.flatMap((r) => r.items));
  const rowLens = $derived(layout.map((r) => r.items.length));
  const starts = $derived(layout.map((_, i) => rowLens.slice(0, i).reduce((a, b) => a + b, 0)));

  function tile(it: Item): { big: string; unit?: string; sub: string; current: boolean } {
    const g = game!;
    switch (it.kind) {
      case "profile": {
        const current = sameProfile(it.p, g.profile);
        return typeof it.p === "object" ? { big: String(it.p.manual), unit: "W", sub: tr("fest", "fixed"), current } : { big: profileLabel(it.p), sub: modeHint(it.p), current };
      }
      case "fps":
        return { big: it.f === 0 ? tr("Aus", "Off") : String(it.f), sub: it.f === 0 ? tr("kein Limit", "no limit") : "FPS", current: it.f === g.fps };
      case "hz":
        return it.hz === 0 ? { big: "Standard", sub: "Windows", current: g.hz === 0 } : { big: String(it.hz), sub: "Hz", current: it.hz === g.hz };
      case "radio": {
        const on = sys[it.what] === true;
        return { big: it.what === "wlan" ? tr("WLAN", "Wi-Fi") : "Bluetooth", sub: on ? tr("an", "on") : tr("aus", "off"), current: on };
      }
      case "toggle": {
        const current = g[it.what] === it.on;
        if (it.what === "overlay") return { big: it.on ? tr("An", "On") : tr("Aus", "Off"), sub: it.on ? tr("FPS, CPU, Akku", "FPS, CPU, battery") : tr("ausgeblendet", "hidden"), current };
        return { big: it.on ? tr("An", "On") : tr("Aus", "Off"), sub: it.on ? tr(`Ziel ${g.fps || 60} FPS`, `target ${g.fps || 60} FPS`) : tr("feste Leistung", "fixed power"), current };
      }
      case "fan":
        return { big: fanLabel(it.l), sub: fanHint(it.l), current: it.l === g.fan };
      default:
        return { big: "", sub: "", current: false };
    }
  }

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
    const current = items.findIndex((it) => it.kind === "profile" && sameProfile(it.p, game!.profile));
    focus = Math.max(0, current);
    scrollFocus();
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
      game = { ...g, profile: it.p, autotdp: false }; // a fixed profile ends Auto-TDP (backend)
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
    if (it.kind === "radio") {
      const on = sys[it.what] !== true;
      await setRadio(it.what, on);
      sys = { ...sys, [it.what]: on };
      return `${it.what === "wlan" ? tr("WLAN", "Wi-Fi") : "Bluetooth"} ${on ? tr("an", "on") : tr("aus", "off")}`;
    }
    if (it.kind === "toggle") {
      if (it.what === "overlay") {
        await quickSetOverlay(it.on);
        game = { ...g, overlay: it.on };
        return it.on ? tr("Overlay an", "Overlay on") : tr("Overlay aus", "Overlay off");
      }
      await quickSetAutotdp(it.on);
      game = { ...g, autotdp: it.on };
      return it.on ? tr(`Auto-TDP an: Ziel ${g.fps || 60} FPS, für dieses Spiel gespeichert`, `Auto TDP on: target ${g.fps || 60} FPS, saved for this game`) : tr("Auto-TDP aus", "Auto TDP off");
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
    if (busy || !game) {
      if (e === "back") await quickClose();
      return;
    }
    const step = quickStep(focus, e, rowLens);
    if (step.focus !== focus) armed = false;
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
    const unlisten = [onQuickPad(handle), onQuickOpen(load)];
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
  {#if game}
    <header>
      {#if logo}
        <img class="logo" src={logo} alt={game.title} />
      {:else}
        <h1>{game.title}</h1>
      {/if}
    </header>
    {#each layout as row, r}
      {#if row.title}<h2>{row.title}</h2>{/if}
      <div class="row" style:--cols={row.items.length}>
        {#each row.items as it, k}
          {@const i = starts[r] + k}
          {#if it.kind === "slider"}
            {@const v = sys[it.what] ?? 0}
            <div id="q-{i}" class="tile slider" class:focus={i === focus}>
              <span class="name">{it.what === "brightness" ? tr("Helligkeit", "Brightness") : tr("Lautstärke", "Volume")}</span>
              <span class="value">{v} %</span>
              <span class="track" aria-hidden="true"><span style:width="{v}%"></span></span>
            </div>
          {:else if it.kind === "end"}
            <div id="q-{i}" class="tile end" class:focus={i === focus} class:armed>
              <span class="big">{armed ? tr("Wirklich beenden?", "Really end it?") : tr("Spiel beenden", "End game")}</span>
              <small>{armed ? tr("A bestätigt", "A confirms") : tr("ohne Speichern", "without saving")}</small>
            </div>
          {:else}
            {@const t = tile(it)}
            <div id="q-{i}" class="tile" class:focus={i === focus} class:current={t.current} class:word={Number.isNaN(Number(t.big))}>
              <span class="big">{t.big}{#if t.unit}<i>{t.unit}</i>{/if}</span>
              <small>{t.sub}</small>
            </div>
          {/if}
        {/each}
      </div>
    {/each}
    <p class="status" aria-live="polite">{status}</p>
  {:else}
    <h1>{tr("Kein Spiel läuft", "No game is running")}</h1>
  {/if}
  <p class="hint"><b>A</b>{tr("Anwenden", "Apply")} <b>Y</b>{tr("Bibliothek", "Library")} <b>B</b>{tr("Zurück", "Back")}</p>
</div>

<style>
  /* The app sizes rem by the window width (100vw / 80); this narrow window sizes its own text in em. */
  .bg {
    position: fixed; inset: -3em; z-index: 0; background: #0d1017 center / cover;
    filter: blur(2.5em) saturate(1.3); opacity: 0.6; font-size: calc(100vw / 22.5);
  }
  .panel {
    font-size: calc(100vw / 22.5);
    position: fixed; inset: 0; z-index: 1; box-sizing: border-box; padding: 1.25em 1.125em 1.25em;
    overflow-y: auto; scrollbar-width: none;
    display: flex; flex-direction: column; gap: 0.5em;
    background: linear-gradient(180deg, rgba(10, 12, 20, 0.45) 0%, rgba(10, 12, 20, 0.88) 60%);
    color: #eef1f7; font-family: system-ui, sans-serif;
    border-right: 1px solid rgba(255, 255, 255, 0.1);
  }
  .bar { display: flex; justify-content: space-between; font-size: 0.875em; color: rgba(238, 241, 247, 0.75); font-variant-numeric: tabular-nums; }
  .bar .low { color: #ffb4a8; }
  header { min-height: 4.5em; display: flex; align-items: flex-end; margin: 0.25em 0; }
  .logo { max-width: 100%; max-height: 6em; object-fit: contain; object-position: left bottom; filter: drop-shadow(0 0.25em 1em rgba(0, 0, 0, 0.6)); }
  h1 { margin: 0; font-size: 1.5em; font-weight: 600; line-height: 1.2; letter-spacing: -0.02em; }
  h2 { margin: 0.9em 0 0.1em; font-size: 0.8125em; font-weight: 600; color: rgba(238, 241, 247, 0.6); }
  .row { display: grid; grid-template-columns: repeat(var(--cols), 1fr); gap: 0.5em; padding: 0 0.25em; }
  .tile {
    min-height: 3.6em; padding: 0.55em 0.4em 0.5em; border-radius: 0.875em; box-sizing: border-box;
    display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 0.15em; text-align: center;
    background: rgba(255, 255, 255, 0.08); backdrop-filter: blur(0.75em);
    transition: transform 120ms ease-out, background 120ms ease-out;
  }
  .big { font-size: 1.375em; font-weight: 600; line-height: 1; font-variant-numeric: tabular-nums; letter-spacing: -0.02em; }
  .big i { font-style: normal; font-size: 0.6em; font-weight: 500; margin-left: 0.1em; color: rgba(238, 241, 247, 0.7); }
  .word .big { font-size: 0.9375em; letter-spacing: 0; }
  small { font-size: 0.6875em; color: rgba(238, 241, 247, 0.55); line-height: 1.1; }
  .tile.current { background: rgba(150, 190, 255, 0.22); box-shadow: inset 0 0 0 1px rgba(170, 205, 255, 0.45); }
  .tile.current small::before { content: "✓ "; color: #b9d3ff; }
  .tile.focus { background: #eef1f7; color: #10131c; transform: scale(1.04); box-shadow: 0 0 2em rgba(150, 190, 255, 0.45); }
  .tile.focus small, .tile.focus .big i { color: rgba(16, 19, 28, 0.6); }
  .tile.focus.current small::before { color: #2f5fb3; }
  .slider { min-height: 0; padding: 0.6em 0.9em 0.7em; display: grid; grid-template-columns: 1fr auto; align-items: baseline; gap: 0.45em 0.5em; text-align: left; }
  .slider .name { font-size: 0.9375em; font-weight: 600; }
  .slider .value { font-size: 0.875em; font-variant-numeric: tabular-nums; color: rgba(238, 241, 247, 0.75); }
  .slider.focus .value { color: rgba(16, 19, 28, 0.7); }
  .track { grid-column: 1 / -1; height: 0.375em; border-radius: 999px; background: rgba(255, 255, 255, 0.14); overflow: hidden; }
  .track span { display: block; height: 100%; border-radius: inherit; background: #b9d3ff; transition: width 120ms ease-out; }
  .slider.focus .track { background: rgba(16, 19, 28, 0.15); }
  .slider.focus .track span { background: #2f5fb3; }
  .end { min-height: 3em; margin-top: 0.75em; background: rgba(255, 120, 100, 0.12); }
  .end .big { font-size: 0.9375em; letter-spacing: 0; }
  .end.focus { background: #ffd9d2; color: #3a0d06; box-shadow: 0 0 2em rgba(255, 120, 100, 0.4); }
  .end.focus small { color: rgba(58, 13, 6, 0.65); }
  .end.armed.focus { background: #ff8a76; }
  .status { margin: 0.5em 0 0; min-height: 1.25em; font-size: 0.875em; color: rgba(238, 241, 247, 0.75); }
  .hint { margin: auto 0 0; padding-top: 0.75em; font-size: 0.9375em; color: rgba(238, 241, 247, 0.65); display: flex; gap: 1.25em; align-items: center; }
  .hint b { display: inline-grid; place-items: center; width: 1.6em; height: 1.6em; border-radius: 50%; background: rgba(255, 255, 255, 0.14); color: #eef1f7; font-size: 0.875em; margin-right: -0.75em; }
  @media (prefers-reduced-motion: reduce) { .tile, .track span { transition: none; } }
</style>
