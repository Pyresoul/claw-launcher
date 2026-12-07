<script lang="ts">
  import type { Achievement, PadEvent } from "./api";
  import { locale, tr } from "./i18n.svelte";
  import { moveFocus } from "./nav";

  let { title, list, onclose }: { title: string; list: Achievement[]; onclose: () => void } = $props();

  const COLS = 2;
  let focus = $state(0);
  const unlocked = $derived(list.filter((a) => a.unlocked).length);
  const secret = (a: Achievement) => a.hidden && !a.unlocked;
  const when = (t: number) => new Date(t * 1000).toLocaleDateString(locale(), { day: "2-digit", month: "2-digit", year: "numeric" });

  /** Pad input while the list is open (called by the page). */
  export function handle(e: PadEvent) {
    if (e === "up" || e === "down" || e === "left" || e === "right") focus = moveFocus(focus, e, list.length, COLS);
    else if (e === "back" || e === "next_source") onclose();
  }

  $effect(() => {
    document.getElementById(`ach-${focus}`)?.scrollIntoView({ block: "nearest" });
  });
</script>

<div class="sheet" role="dialog" aria-label={tr("Erfolge", "Achievements")}>
  <header>
    <div>
      <h1>{tr("Erfolge", "Achievements")}</h1>
      <p>{title}</p>
    </div>
    <div class="progress">
      <span>{tr(`${unlocked} von ${list.length}`, `${unlocked} of ${list.length}`)}</span>
      <span class="track" aria-hidden="true"><span style:width="{(unlocked / list.length) * 100}%"></span></span>
    </div>
  </header>
  <ul>
    {#each list as a, i}
      <li id="ach-{i}" class:focus={i === focus} class:locked={!a.unlocked}>
        {#if a.icon}<img src={a.icon} alt="" loading="lazy" />{:else}<span class="noicon"></span>{/if}
        <div>
          <h2>{secret(a) ? tr("Versteckter Erfolg", "Hidden achievement") : a.name}</h2>
          <p>{secret(a) ? tr("Wird beim Freischalten verraten", "Revealed when you unlock it") : a.description}</p>
        </div>
        {#if a.time}<time>{when(a.time)}</time>{/if}
      </li>
    {/each}
  </ul>
  <div class="keys-hint hint"><span><b>B</b>{tr("Zurück", "Back")}</span></div>
</div>

<style>
  header { display: flex; align-items: flex-end; justify-content: space-between; gap: 3rem; }
  header h1 { margin: 0; font-size: 2.75rem; font-weight: 600; line-height: 1.15; letter-spacing: -0.02em; }
  header p { margin: 0.25rem 0 0; font-size: 1.125rem; color: var(--ink-2); }
  .progress { width: 20rem; display: grid; gap: 0.625rem; font-size: 1.125rem; font-weight: 600; text-align: right; font-variant-numeric: tabular-nums; }
  .track { height: 0.3125rem; border-radius: 999px; background: var(--fill-2); overflow: hidden; }
  .track span { display: block; height: 100%; border-radius: inherit; background: var(--focus); transform-origin: left; animation: fill 900ms 150ms var(--ease) backwards; }
  @keyframes fill { from { transform: scaleX(0); } }
  ul {
    list-style: none; margin: 0.75rem -1rem 0; padding: 1rem 0 2rem; flex: 1; min-height: 0; overflow-y: auto; scrollbar-width: none; scroll-padding: 1rem 0 2rem;
    display: grid; grid-template-columns: 1fr 1fr; gap: 0.25rem 1rem; align-content: start;
    mask-image: linear-gradient(180deg, transparent 0, #000 0.75rem, #000 calc(100% - 1.5rem), transparent 100%);
  }
  li { display: grid; grid-template-columns: 3.5rem 1fr auto; align-items: center; gap: 1rem; padding: 0.625rem 1rem; border-radius: 1rem; min-width: 0; }
  li div { min-width: 0; }
  img, .noicon { width: 3.5rem; height: 3.5rem; border-radius: 0.5rem; background: var(--fill); display: block; }
  h2 { margin: 0; font-size: 1.1875rem; font-weight: 600; line-height: 1.3; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  li p { margin: 0.125rem 0 0; font-size: 1rem; line-height: 1.35; color: var(--ink-2); display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
  time { align-self: start; padding-top: 0.25rem; font-size: 0.9375rem; color: var(--ink-2); font-variant-numeric: tabular-nums; }
  .locked h2 { color: var(--ink-2); }
  .focus { background: var(--focus); color: var(--on-focus); }
  .focus h2 { color: var(--on-focus); }
  .focus p, .focus time { color: var(--on-focus-2); }
  .hint { height: 4rem; flex-shrink: 0; justify-content: flex-end; font-size: 1.0625rem; }
</style>
