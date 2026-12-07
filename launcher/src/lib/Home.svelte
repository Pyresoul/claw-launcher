<script lang="ts">
  import type { Art, Download, Game } from "./api";
  import { imageUrl } from "./api";
  import Icon from "./Icon.svelte";
  import { generatedCover } from "./format";
  import { locale, tr } from "./i18n.svelte";
  import { tabLabel, type Tab } from "./nav";
  import type { Snippet } from "svelte";

  let {
    games, focus, tabs, tab, query, art, subtitle, download = null, favorites = new Set(), children,
  }: {
    games: Game[]; focus: number; tabs: Tab[]; tab: Tab; query: string;
    art: Record<string, Art>; subtitle: string;
    /** Running Steam download. */
    download?: Download | null;
    /** Ids shown with a star on their tile. */
    favorites?: Set<string>;
    /** Replaces the game info and grid (used by the emulators tab). */
    children?: Snippet;
  } = $props();


  let clock = $state(time());
  function time() {
    return new Date().toLocaleTimeString(locale(), { hour: "2-digit", minute: "2-digit" });
  }
  $effect(() => {
    const t = setInterval(() => (clock = time()), 15000);
    return () => clearInterval(t);
  });

  $effect(() => {
    document.getElementById(`tile-${focus}`)?.scrollIntoView({ block: "nearest" });
  });

  // The active tab stays visible when the bar scrolls.
  $effect(() => {
    document.getElementById(`tab-${tab}`)?.scrollIntoView({ block: "nearest", inline: "nearest" });
  });

  const focused = $derived(games[focus]);
</script>

<div class="home">
  <header>
    <span class="key-cap lb" aria-hidden="true">LB</span>
    <nav class="tabs" aria-label="Stores">
      {#each tabs as t}
        <span id="tab-{t}" class:on={t === tab}>{tabLabel(t)}</span>
      {/each}
    </nav>
    <span class="key-cap lb" aria-hidden="true">RB</span>
    <div class="right">
      {#if download}<div class="download"><span>{download.title}</span>{download.paused ? tr("Pause", "Paused") : `${download.percent} %`}</div>{/if}
      <div class="search" class:filled={query} class:off={children && tab !== "start"}><span class="key-cap">Y</span><span class="query">{query || tr("Suchen", "Search")}</span></div>
      <div class="search"><span class="key-cap"><Icon name="menu" /></span>{tr("Einstellungen", "Settings")}</div>
      <div class="clock">{clock}</div>
    </div>
  </header>

  {#if children}
    {@render children()}
  {:else}
  <section class="page-info">
    {#if focused}
      <h1>{focused.title}</h1>
      <p>{subtitle}</p>
    {/if}
  </section>

  {#if games.length === 0}
    <p class="page-empty">{query ? tr(`Keine Spiele zu „${query}“`, `No games for “${query}”`) : tr("Keine Spiele in diesem Store", "No games in this store")}</p>
  {:else}
    {#key tab}
    <ul class="tiles grid">
      {#each games as g, i (g.id)}
        {@const cover = imageUrl(art[g.id]?.cover ?? null)}
        {@const gen = generatedCover(g.title)}
        <li
          id="tile-{i}"
          style:--i={i < 18 ? i : 0}
          class="tile tile-base"
          class:focus={i === focus}
          style:background-image={cover ? `url("${cover}")` : `linear-gradient(160deg, ${gen.from}, ${gen.to})`}
        >
          {#if !cover}<span class="gen-title">{g.title}</span>{/if}
          {#if favorites.has(g.id)}<span class="star" aria-label={tr("Favorit", "Favorite")}><Icon name="star" /></span>{/if}
        </li>
      {/each}
    </ul>
    {/key}
  {/if}
  {/if}
</div>

<style>
  .home { position: relative; z-index: 1; height: 100vh; display: flex; flex-direction: column; padding: 2rem 3.5rem 0; box-sizing: border-box; }
  header { display: flex; align-items: center; gap: 0.75rem; height: 2.75rem; flex-shrink: 0; }
  .lb { flex-shrink: 0; padding: 0 0.5rem; font-size: 0.8125rem; color: var(--ink-2); background: var(--fill); }
  /* With many stores and consoles the bar scrolls instead of pushing search and clock off the screen. */
  .tabs { display: flex; gap: 0.25rem; min-width: 0; flex: 0 1 auto; overflow-x: auto; scrollbar-width: none; padding: 0 0.75rem; margin: 0 -0.5rem; scroll-padding: 0 3rem; mask-image: linear-gradient(90deg, transparent 0, #000 0.75rem, #000 calc(100% - 0.75rem), transparent 100%); }
  .tabs span { flex-shrink: 0; white-space: nowrap; padding: 0.5rem 1.125rem; border-radius: 999px; font-size: 1.125rem; line-height: 1.5rem; color: var(--ink-2); }
  .tabs span:last-child { margin-right: 0.75rem; } /* end padding of a scrolling flex row is ignored */
  .tabs span.on { background: var(--focus); color: var(--on-focus); font-weight: 600; }
  .right { margin-left: auto; padding-left: 1.5rem; flex-shrink: 0; display: flex; align-items: center; gap: 1.75rem; font-size: 1.125rem; }
  .download { display: flex; gap: 0.5rem; font-size: 1rem; font-variant-numeric: tabular-nums; }
  .download span { max-width: 8rem; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; color: var(--ink-2); }
  .search { display: flex; align-items: center; gap: 0.5rem; color: var(--ink-2); }
  /* Keeps its place, so the tab bar does not change width under the active tab. */
  .search.off { visibility: hidden; }
  .search.filled { color: var(--ink); font-weight: 600; }
  .query { max-width: 14rem; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .clock { font-weight: 600; font-variant-numeric: tabular-nums; }
  .grid { grid-template-columns: repeat(6, 1fr); }
  .tile { aspect-ratio: 2 / 3; background-size: cover; background-position: center; display: flex; align-items: flex-end; }
  .tile:not(.focus) { box-shadow: 0 0.75rem 1.5rem rgba(0, 0, 0, 0.35); }
  /* Covers deal out when a tab opens. "translate" leaves the focus scale (transform) alone. */
  .tile { animation: deal 380ms var(--ease) backwards; animation-delay: calc(var(--i) * 18ms); }
  @keyframes deal { from { opacity: 0; translate: 0 1.75rem; } }
  /* One light sweep over the cover that gets the focus. */
  .tile.focus::before {
    content: ""; position: absolute; inset: 0; border-radius: inherit; background: linear-gradient(115deg, transparent 42%, rgba(255, 255, 255, 0.32) 50%, transparent 58%) no-repeat;
    background-size: 300% 100%; background-position: 130% 0; animation: sweep 750ms 120ms ease-out;
  }
  @keyframes sweep { from { background-position: 130% 0; } to { background-position: -30% 0; } }
  /* A hairline keeps dark covers off the dark page. */
  .tile::after { content: ""; position: absolute; inset: 0; border-radius: inherit; box-shadow: inset 0 0 0 1px var(--line); }
  .star {
    position: absolute; top: 0.5rem; right: 0.5rem; width: 1.75rem; height: 1.75rem; border-radius: 50%;
    display: grid; place-items: center; font-size: 1rem; color: var(--gold); background: rgb(from var(--bg) r g b / 0.78);
  }
  .gen-title { padding: 1rem; font-size: 1.25rem; font-weight: 600; line-height: 1.2; text-wrap: balance; }
</style>
