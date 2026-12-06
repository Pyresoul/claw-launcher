<script lang="ts">
  import { onMount } from "svelte";
  import { imageUrl, listCaptures, openCapture, type Capture, type PadEvent } from "./api";
  import { errText, locale, tr } from "./i18n.svelte";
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

<section class="info">
  {#if focused}
    <h1>{focused.video ? "Clip" : "Screenshot"}</h1>
    <p>{when(focused)}, {focused.name}</p>
  {/if}
</section>

{#if list === null}
  <p class="empty">{tr("Aufnahmen werden geladen …", "Loading captures …")}</p>
{:else if list.length === 0}
  <p class="empty">{tr("Noch keine Aufnahmen. Im Spiel: View + Y für einen Screenshot, View + X für die letzten 30 Sekunden als Clip.", "No captures yet. In a game: View + Y takes a screenshot, View + X saves the last 30 seconds as a clip.")}</p>
{:else}
  <ul class="grid">
    {#each list as c, i (c.path)}
      <li id="cap-{i}" class="tile" class:focus={i === focus} class:video={c.video} style:background-image={c.video ? "none" : `url("${imageUrl(c.path)}")`}>
        {#if c.video}<span class="play" aria-hidden="true">▶</span><span class="label">Clip</span>{/if}
      </li>
    {/each}
  </ul>
{/if}
{#if status}<p class="status">{status}</p>{/if}
<p class="hint"><b>A</b>{tr("Öffnen", "Open")}</p>

<style>
  .info { min-height: 6.5rem; padding-top: 1.75rem; }
  .info h1 { margin: 0; font-size: 2.75rem; font-weight: 600; letter-spacing: -0.03rem; }
  .info p { margin: 0.375rem 0 0; font-size: 1.125rem; color: rgba(238, 241, 247, 0.65); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .grid {
    list-style: none; margin: 0; padding: 1rem 0.75rem 3rem; flex: 1; overflow-y: auto; scrollbar-width: none;
    display: grid; grid-template-columns: repeat(4, 1fr); gap: 1.375rem; align-content: start;
  }
  .tile {
    aspect-ratio: 16 / 9; border-radius: 0.875rem; background: #1a1f2c center / cover; position: relative;
    box-shadow: 0 0.625rem 1.875rem rgba(0, 0, 0, 0.45); display: grid; place-items: center; transition: transform 120ms ease-out;
  }
  .tile.focus { outline: 0.25rem solid #eef1f7; outline-offset: 0.3125rem; transform: scale(1.04); box-shadow: 0 0 3.75rem rgba(150, 190, 255, 0.45); }
  .play { font-size: 2.5rem; color: rgba(238, 241, 247, 0.85); }
  .label { position: absolute; left: 0.875rem; bottom: 0.625rem; font-size: 1rem; font-weight: 600; color: rgba(238, 241, 247, 0.75); }
  .empty { margin-top: 3rem; font-size: 1.375rem; color: rgba(238, 241, 247, 0.65); max-width: 50rem; line-height: 1.5; }
  .status { font-size: 1.0625rem; color: #ffb4a8; }
  .hint { position: fixed; right: 3.5rem; bottom: 1.75rem; margin: 0; font-size: 1.0625rem; color: rgba(238, 241, 247, 0.7); }
  .hint b { display: inline-grid; place-items: center; width: 1.75rem; height: 1.75rem; border-radius: 50%; background: rgba(255, 255, 255, 0.14); color: #eef1f7; font-size: 0.9375rem; margin-right: 0.5rem; }
  @media (prefers-reduced-motion: reduce) { .tile { transition: none; } }
</style>
