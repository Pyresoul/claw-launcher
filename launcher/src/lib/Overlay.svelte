<script lang="ts">
  import { onMount } from "svelte";
  import { tr } from "./i18n.svelte";
  import { overlayStats, type OverlayStats } from "./api";

  let s = $state<OverlayStats | null>(null);

  onMount(() => {
    // Inline, so only this window is see-through; the shared CSS bundle gives body the library background.
    for (const el of [document.documentElement, document.body]) Object.assign(el.style, { background: "transparent", margin: "0", overflow: "hidden" });
    const tick = () => !document.hidden && overlayStats().then((v) => (s = v)).catch(() => {});
    tick();
    const t = setInterval(tick, 1000);
    return () => clearInterval(t);
  });

  const fps = $derived(s?.fps == null ? "–" : Math.round(s.fps).toString());
  const battery = $derived.by(() => {
    const b = s?.battery;
    if (!b) return null;
    const w = s?.battery_w != null ? ` ${s.battery_w.toFixed(1)} W` : "";
    return `${b.percent} %${b.charging ? tr(" lädt", " charging") : ""}${w}`;
  });
</script>

<div class="box" aria-hidden="true">
  <div class="fps"><b>{fps}</b><span>FPS</span>{#if s?.frame_ms != null}<em>{s.frame_ms.toFixed(1)} ms</em>{/if}</div>
  <dl>
    {#if s?.cpu_temp != null}<div><dt>CPU</dt><dd>{s.cpu_temp} °C{#if s.cpu_load != null}, {Math.round(s.cpu_load)} %{/if}</dd></div>
    {:else if s?.cpu_load != null}<div><dt>CPU</dt><dd>{Math.round(s.cpu_load)} %</dd></div>{/if}
    {#if battery}<div><dt>{tr("Akku", "Battery")}</dt><dd>{battery}</dd></div>{/if}
    {#if s?.auto_watts != null}<div><dt>Auto-TDP</dt><dd>{s.auto_watts} W</dd></div>{/if}
  </dl>
</div>

<style>
  /* Sized by the window width like the quick menu: 230 logical px wide. */
  .box {
    font-size: calc(100vw / 14.4); padding: 0.6em 0.85em 0.65em; border-radius: 0.75em; box-sizing: border-box; width: 100vw;
    background: rgb(from var(--bg) r g b / 0.72); font-variant-numeric: tabular-nums;
  }
  .fps { display: flex; align-items: baseline; gap: 0.35em; }
  .fps b { font-size: 1.875em; font-weight: 600; line-height: 1; letter-spacing: -0.02em; }
  .fps span, .fps em { font-size: 0.8125em; font-style: normal; color: var(--ink-2); }
  .fps em { margin-left: auto; }
  dl { margin: 0.4em 0 0; display: grid; gap: 0.1em; }
  dl div { display: flex; justify-content: space-between; gap: 0.75em; font-size: 0.8125em; }
  dt { color: var(--ink-2); }
  dd { margin: 0; font-weight: 600; }
</style>
