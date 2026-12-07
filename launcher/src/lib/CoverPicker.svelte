<script lang="ts">
  import { onMount } from "svelte";
  import { coverOptions, imageUrl, setCover, type Art, type CoverOption, type PadEvent } from "./api";
  import { errText, tr } from "./i18n.svelte";
  import { moveFocus } from "./nav";

  let { id, title, onpick, onclose }: { id: string; title: string; onpick: (art: Art) => void; onclose: () => void } = $props();

  const COLS = 6;
  let options = $state<CoverOption[] | null>(null);
  let focus = $state(0); // 0 = automatic cover
  let busy = $state(false);
  let status = $state("");

  /** Pad input while the picker is open (called by the page). */
  export function handle(e: PadEvent) {
    if (e === "back" || e === "prev_source") onclose();
    else if (busy) return;
    else if (e === "up" || e === "down" || e === "left" || e === "right") focus = moveFocus(focus, e, (options?.length ?? 0) + 1, COLS);
    else if (e === "confirm") pick(focus === 0 ? null : options![focus - 1].source);
  }

  async function pick(source: string | null) {
    busy = true;
    status = tr("Cover wird übernommen …", "Applying the cover …");
    try {
      onpick(await setCover(id, source));
      onclose();
    } catch (err) {
      status = errText(err);
    } finally {
      busy = false;
    }
  }

  $effect(() => {
    document.getElementById(`cov-${focus}`)?.scrollIntoView({ block: "nearest" });
  });

  onMount(() => {
    coverOptions(id)
      .then((l) => (options = l))
      .catch((err) => {
        options = [];
        status = errText(err);
      });
  });
</script>

<div class="sheet" role="dialog" aria-label={tr("Cover wählen", "Choose cover")}>
  <header>
    <h1>{tr("Cover wählen", "Choose cover")}</h1>
    <p>{title}</p>
  </header>
  <ul class="tiles grid">
    <li id="cov-0" class="tile tile-base auto" class:focus={focus === 0}>{tr("Automatisch", "Automatic")}</li>
    {#each options ?? [] as o, i}
      <li id="cov-{i + 1}" class="tile tile-base" class:focus={focus === i + 1}><img src={o.local ? imageUrl(o.thumb) : o.thumb} alt="" loading="lazy" /></li>
    {/each}
  </ul>
  <footer>
    <p aria-live="polite">
      {#if status}{status}
      {:else if options === null}{tr("Cover werden gesucht …", "Looking for covers …")}
      {:else if options.length === 0}{tr("Keine Cover gefunden. Lege eigene Bilder in den Ordner Bilder\\Claw Launcher", "No covers found. Put your own images in the folder Pictures\\Claw Launcher")}
      {:else}{tr("Eigene Bilder: Ordner Bilder\\Claw Launcher", "Own images: folder Pictures\\Claw Launcher")}{/if}
    </p>
    <div class="keys-hint"><span><b>A</b>{tr("Übernehmen", "Apply")}</span><span><b>B</b>{tr("Zurück", "Back")}</span></div>
  </footer>
</div>

<style>
  header h1 { margin: 0; font-size: 2.75rem; font-weight: 600; line-height: 1.15; letter-spacing: -0.02em; }
  header p { margin: 0.25rem 0 0; font-size: 1.125rem; color: var(--ink-2); }
  .grid { grid-template-columns: repeat(6, 1fr); }
  .tile { aspect-ratio: 2 / 3; background: var(--panel); }
  .tile:not(.focus) { box-shadow: 0 0 0 1px var(--line); }
  img { display: block; width: 100%; height: 100%; object-fit: cover; border-radius: inherit; }
  .auto { display: grid; place-items: center; font-size: 1.1875rem; font-weight: 600; }
  footer { display: flex; align-items: center; justify-content: space-between; gap: 2rem; height: 4rem; flex-shrink: 0; font-size: 1.0625rem; color: var(--ink-2); }
  footer p { margin: 0; }
</style>
