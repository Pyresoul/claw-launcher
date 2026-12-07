<script lang="ts">
  import { onMount } from "svelte";
  import { imageUrl, listCaptures, openCapture, type Capture, type PadEvent } from "./api";
  import { errText, locale, tr } from "./i18n.svelte";
  import Icon from "./Icon.svelte";
  import { moveFocus } from "./nav";

  const COLS = 4;
  let list = $state<Capture[] | null>(null);
  let focus = $state(0);
  let status = $state("");

  const focused = $derived(list?.[focus]);
  const when = (c: Capture) => new Date(c.modified * 1000).toLocaleString(locale(), { day: "2-digit", month: "2-digit", hour: "2-digit", minute: "2-digit" });

  /** Pad input while the tab is shown (called by the page). */
  export function handle(e: PadEvent) {
    if (!list?.length) return;
    if (e === "up" || e === "down" || e === "left" || e === "right") focus = Math.max(0, moveFocus(focus, e, list.length, COLS));
    else if (e === "confirm" && focused) openCapture(focused.path).then(() => (status = "")).catch((err) => (status = errText(err)));
  }

  $effect(() => {
    document.getElementById(`cap-${focus}`)?.scrollIntoView({ block: "nearest" });
  });

  onMount(() => {
    listCaptures().then((l) => (list = l)).catch(() => (list = []));
  });
</script>

<section class="page-info">
  {#if focused}
    <h1>{focused.video ? "Clip" : "Screenshot"}</h1>
    <p>{when(focused)}, {focused.name}</p>
  {/if}
</section>

{#if list === null}
  <p class="page-empty">{tr("Aufnahmen werden geladen …", "Loading captures …")}</p>
{:else if list.length === 0}
  <p class="page-empty">{tr("Noch keine Aufnahmen. Im Spiel: View + Y für einen Screenshot, View + X für die letzten 30 Sekunden als Clip.", "No captures yet. In a game: View + Y takes a screenshot, View + X saves the last 30 seconds as a clip.")}</p>
{:else}
  <ul class="tiles grid">
    {#each list as c, i (c.path)}
      <li id="cap-{i}" class="tile tile-base" class:focus={i === focus} class:video={c.video} style:background-image={c.video ? "none" : `url("${imageUrl(c.path)}")`}>
        {#if c.video}<span class="play" aria-hidden="true"><Icon name="play" /></span><span class="label">Clip</span>{/if}
      </li>
    {/each}
  </ul>
{/if}
{#if status}<p class="status">{status}</p>{/if}
{#if focused}<div class="keys-hint hint"><span><b>A</b>{tr("Öffnen", "Open")}</span></div>{/if}

<style>
  .grid { grid-template-columns: repeat(4, 1fr); }
  .tile { aspect-ratio: 16 / 9; background: var(--panel) center / cover; display: grid; place-items: center; }
  .tile:not(.focus) { box-shadow: 0 0 0 1px var(--line); }
  .play { font-size: 2.5rem; }
  .label { position: absolute; left: 1rem; bottom: 0.75rem; font-size: 1rem; font-weight: 600; color: var(--ink-2); }
  .status { margin: 0 0 1.5rem; font-size: 1.0625rem; color: var(--warn); }
  .hint { position: fixed; right: 3.5rem; bottom: 1.5rem; font-size: 1.0625rem; }
</style>
