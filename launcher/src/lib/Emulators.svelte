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

<section class="page-info">
  {#if focused}
    <h1>{focused.name}</h1>
    <p>{focused.system}{focused.installed ? `, ${tr("installiert", "installed")} ${focused.installed.length > 12 ? "" : focused.installed}` : ""}</p>
  {/if}
</section>

{#if emulators.length === 0}
  <p class="page-empty">{tr("Emulatoren werden geladen …", "Loading emulators …")}</p>
{:else}
  <ul class="tiles grid">
    {#each emulators as e, i (e.id)}
      {@const p = progress[e.id]}
      {@const action = emuAction(e, !!p)}
      <li id="emu-{i}" class="tile tile-base" class:focus={i === focus} class:installed={!!e.installed}>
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
  .grid { grid-template-columns: repeat(6, 1fr); }
  .tile { aspect-ratio: 1; padding: 1.125rem; background: var(--panel); display: flex; flex-direction: column; gap: 0.25rem; }
  .tile:not(.focus) { box-shadow: inset 0 0 0 1px var(--line); }
  .system { font-size: 1.3125rem; font-weight: 600; line-height: 1.2; text-wrap: balance; }
  .name { font-size: 1rem; color: var(--ink-2); }
  .action { margin-top: auto; font-size: 1rem; color: var(--ink-2); }
  .tile.installed .action { color: var(--ink); font-weight: 600; }
  .update { font-size: 0.875rem; color: var(--gold); }
  .action.unavailable { color: var(--ink-3); }
  .bar { height: 0.25rem; border-radius: 999px; background: var(--fill-2); overflow: hidden; }
  .bar span { display: block; height: 100%; background: var(--focus); transition: width 100ms linear; }
  .bytes { font-size: 0.875rem; color: var(--ink-2); font-variant-numeric: tabular-nums; }
</style>
