<script lang="ts">
  import type { PadEvent } from "./api";
  import Icon from "./Icon.svelte";
  import { tr } from "./i18n.svelte";
  import { moveFocus } from "./nav";

  let { query, placeholder = tr("Spiel suchen", "Search games"), onchange, onclose }: { query: string; placeholder?: string; onchange: (q: string) => void; onclose: () => void } = $props();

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

<div class="kbd" role="dialog" aria-label={placeholder}>
  <div class="field" class:empty={!query}>{#if query}{query}<span class="caret"></span>{:else}<span class="caret"></span>{placeholder}{/if}</div>
  <div class="keys">
    {#each KEYS as k, i}
      <span class="key" class:wide={k.length > 1} class:on={i === focus}>{#if k === "⌫"}<Icon name="erase" />{:else}{k === "Leer" ? tr("Leer", "Space") : k === "Fertig" ? tr("Fertig", "Done") : k}{/if}</span>
    {/each}
  </div>
  <div class="keys-hint hint"><span><b>A</b>{tr("Eingeben", "Enter")}</span><span><b>X</b>{tr("Löschen", "Delete")}</span><span><b>B</b>{tr("Fertig", "Done")}</span></div>
</div>

<style>
  @keyframes pop { from { opacity: 0; transform: translateX(-50%) translateY(2rem); } }
  .kbd {
    position: fixed; z-index: 3; box-sizing: border-box; background: var(--panel); border: 1px solid var(--line); border-radius: 1.5rem; padding: 1.5rem; box-shadow: 0 2rem 5rem rgba(0, 0, 0, 0.6);
    left: 50%; bottom: 2.5rem; transform: translateX(-50%); animation: pop 260ms var(--ease); width: 46rem;
  }
  .field { display: flex; align-items: center; gap: 0.1875rem; white-space: pre; font-size: 1.5rem; line-height: 2rem; padding: 0.25rem 0.5rem 1.25rem; }
  .field.empty { color: var(--ink-2); }
  .caret { width: 0.125rem; height: 1.625rem; background: var(--focus); }
  .keys { display: grid; grid-template-columns: repeat(10, 1fr); gap: 0.375rem; }
  .key { display: grid; place-items: center; height: 3.25rem; border-radius: 0.75rem; background: var(--fill); font-size: 1.25rem; font-weight: 600; }
  /* One cell per key so the visual grid matches moveFocus' index grid. */
  .key.wide { font-size: 1rem; }
  .key.on { background: var(--focus); color: var(--on-focus); }
  .hint { margin: 1.25rem 0.5rem 0; font-size: 1.0625rem; }
</style>
