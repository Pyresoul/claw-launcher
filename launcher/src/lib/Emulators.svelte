<script lang="ts">
  import type { EmuProgress, EmuStatus } from "./api";
  import { tr } from "./i18n.svelte";
  import { emuAction, emuUpdate, formatProgress } from "./emu";

  let { emulators, focus, progress }: { emulators: EmuStatus[]; focus: number; progress: Record<string, EmuProgress> } = $props();

  $effect(() => {
    document.getElementById(`emu-${focus}`)?.scrollIntoView({ block: "nearest" });
  });

  const focused = $derived(emulators[focus]);
</script>

<section class="info">
  {#if focused}
    <h1>{focused.name}</h1>
    <p>{focused.system}{focused.installed ? `, ${tr("installiert", "installed")} ${focused.installed.length > 12 ? "" : focused.installed}` : ""}</p>
  {/if}
</section>

{#if emulators.length === 0}
  <p class="empty">{tr("Emulatoren werden geladen …", "Loading emulators …")}</p>
{:else}
  <ul class="grid">
    {#each emulators as e, i (e.id)}
      {@const p = progress[e.id]}
      {@const action = emuAction(e, !!p)}
      <li id="emu-{i}" class="tile" class:focus={i === focus} class:installed={!!e.installed}>
        <span class="system">{e.system}</span>
        <span class="name">{e.name}</span>
        <span class="action {action.kind}">{action.label}</span>
        {#if !p && emuUpdate(e)}<span class="update">{emuUpdate(e)}</span>{/if}
        {#if p}
          <span class="bar"><span style:width="{p.total ? Math.min(100, (p.done / p.total) * 100) : 5}%"></span></span>
          <span class="bytes">{formatProgress(p.done, p.total)}</span>
        {/if}
      </li>
    {/each}
  </ul>
{/if}

<style>
  .info { min-height: 6.5rem; padding-top: 1.75rem; }
  .info h1 { margin: 0; font-size: 2.75rem; font-weight: 600; letter-spacing: -0.03rem; }
  .info p { margin: 0.375rem 0 0; font-size: 1.125rem; color: rgba(238, 241, 247, 0.65); }
  .grid {
    list-style: none; margin: 0; padding: 1rem 0.75rem 3rem; flex: 1; overflow-y: auto; scrollbar-width: none;
    display: grid; grid-template-columns: repeat(6, 1fr); gap: 1.375rem; align-content: start;
  }
  .tile {
    aspect-ratio: 4 / 5; border-radius: 0.875rem; padding: 1.125rem; box-sizing: border-box;
    background: rgba(255, 255, 255, 0.06); backdrop-filter: blur(0.75rem);
    display: flex; flex-direction: column; gap: 0.375rem; transition: transform 120ms ease-out;
  }
  .tile.installed { background: rgba(255, 255, 255, 0.11); }
  .tile.focus { outline: 0.25rem solid #eef1f7; outline-offset: 0.3125rem; transform: scale(1.06); box-shadow: 0 0 3.75rem rgba(150, 190, 255, 0.45); }
  .system { font-size: 1.5rem; font-weight: 600; line-height: 1.1; }
  .name { font-size: 1rem; color: rgba(238, 241, 247, 0.65); }
  .action { margin-top: auto; font-size: 0.9375rem; font-weight: 600; }
  .update { font-size: 0.8125rem; color: #ffd27a; }
  .action.unavailable { color: rgba(238, 241, 247, 0.45); }
  .bar { height: 0.375rem; border-radius: 999px; background: rgba(255, 255, 255, 0.12); overflow: hidden; }
  .bar span { display: block; height: 100%; background: #eef1f7; transition: width 100ms linear; }
  .bytes { font-size: 0.8125rem; color: rgba(238, 241, 247, 0.65); font-variant-numeric: tabular-nums; }
  .empty { margin-top: 3rem; font-size: 1.375rem; color: rgba(238, 241, 247, 0.65); }
  @media (prefers-reduced-motion: reduce) { .tile, .bar span { transition: none; } }
</style>
