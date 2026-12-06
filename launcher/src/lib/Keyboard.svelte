<script lang="ts">
  import type { PadEvent } from "./api";
  import { tr } from "./i18n.svelte";
  import { moveFocus } from "./nav";

  let { query, onchange, onclose }: { query: string; onchange: (q: string) => void; onclose: () => void } = $props();

  const COLS = 10;
  const KEYS = [..."ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789", "Leer", "⌫", "Fertig"];
  let focus = $state(0);

  /** Called by the page for every pad/keyboard event while the search is open. */
  export function handle(e: PadEvent) {
    if (e === "up" || e === "down" || e === "left" || e === "right") {
      focus = moveFocus(focus, e, KEYS.length, COLS);
    } else if (e === "confirm") {
      press(KEYS[focus]);
    } else if (e === "back") {
      onclose();
    } else if (e === "details") {
      press("⌫");
    }
  }

  function press(key: string) {
    if (key === "Fertig") onclose();
    else if (key === "⌫") onchange(query.slice(0, -1));
    else if (key === "Leer") onchange(query + " ");
    else onchange(query + key.toLowerCase());
  }
</script>

<div class="kbd" role="dialog" aria-label={tr("Spiel suchen", "Search games")}>
  <div class="field">{query || tr("Spiel suchen", "Search games")}<span class="caret"></span></div>
  <div class="keys">
    {#each KEYS as k, i}
      <span class="key" class:wide={k.length > 1} class:on={i === focus}>{k === "Leer" ? tr("Leer", "Space") : k === "Fertig" ? tr("Fertig", "Done") : k}</span>
    {/each}
  </div>
  <p class="hint"><b>A</b>{tr("Eingeben", "Enter")} <b>X</b>{tr("Löschen", "Delete")} <b>B</b>{tr("Fertig", "Done")}</p>
</div>

<style>
  .kbd {
    position: fixed; left: 50%; bottom: 2.5rem; transform: translateX(-50%); z-index: 3; width: 46rem;
    background: rgba(20, 24, 36, 0.92); backdrop-filter: blur(1.5rem); border-radius: 1.5rem; padding: 1.5rem;
    box-shadow: 0 1.5rem 4rem rgba(0, 0, 0, 0.55);
  }
  .field { font-size: 1.5rem; padding: 0.75rem 1.25rem; border-radius: 999px; background: rgba(255, 255, 255, 0.08); margin-bottom: 1.25rem; }
  .caret { display: inline-block; width: 0.125rem; height: 1.4rem; background: #eef1f7; margin-left: 0.125rem; vertical-align: middle; }
  .keys { display: grid; grid-template-columns: repeat(10, 1fr); gap: 0.5rem; }
  .key { display: grid; place-items: center; height: 3.25rem; border-radius: 0.75rem; background: rgba(255, 255, 255, 0.07); font-size: 1.25rem; font-weight: 600; }
  /* One cell per key so the visual grid matches moveFocus' index grid. */
  .key.wide { font-size: 0.9375rem; }
  .key.on { background: #eef1f7; color: #10131c; }
  .hint { margin: 1rem 0 0; font-size: 1rem; color: rgba(238, 241, 247, 0.65); display: flex; gap: 1.25rem; align-items: center; }
  .hint b { display: inline-grid; place-items: center; width: 1.6rem; height: 1.6rem; border-radius: 50%; background: rgba(255, 255, 255, 0.14); color: #eef1f7; font-size: 0.875rem; margin-right: -0.75rem; }
</style>
