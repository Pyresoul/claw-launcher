<script lang="ts">
  import type { Art, Game } from "./api";
  import { imageUrl } from "./api";
  import { generatedCover } from "./format";
  import { locale, tr } from "./i18n.svelte";
  import { tabLabel, type Tab } from "./nav";
  import type { Snippet } from "svelte";

  let {
    games, focus, tabs, tab, query, art, subtitle, favorites = new Set(), children,
  }: {
    games: Game[]; focus: number; tabs: Tab[]; tab: Tab; query: string;
    art: Record<string, Art>; subtitle: string;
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
    <nav class="tabs" aria-label="Stores">
      {#each tabs as t}
        <span id="tab-{t}" class:on={t === tab}>{tabLabel(t)}</span>
      {/each}
    </nav>
    <div class="search" class:filled={query}>{query || tr("Spiel suchen", "Search games")}</div>
    <div class="clock">{clock}</div>
  </header>

  {#if children}
    {@render children()}
  {:else}
  <section class="info">
    {#if focused}
      <h1>{focused.title}</h1>
      <p>{subtitle}</p>
    {/if}
  </section>

  {#if games.length === 0}
    <p class="empty">{query ? tr(`Keine Spiele zu „${query}“`, `No games for “${query}”`) : tr("Keine Spiele in diesem Store", "No games in this store")}</p>
  {:else}
    <ul class="grid">
      {#each games as g, i (g.id)}
        {@const cover = imageUrl(art[g.id]?.cover ?? null)}
        {@const gen = generatedCover(g.title)}
        <li
          id="tile-{i}"
          class="tile"
          class:focus={i === focus}
          style:background-image={cover ? `url("${cover}")` : `linear-gradient(160deg, ${gen.from}, ${gen.to})`}
        >
          {#if !cover}<span class="gen-title">{g.title}</span>{/if}
          {#if favorites.has(g.id)}<span class="star" aria-label={tr("Favorit", "Favorite")}>&#9733;</span>{/if}
        </li>
      {/each}
    </ul>
  {/if}
  {/if}
</div>

<style>
  .home { position: relative; z-index: 1; height: 100vh; display: flex; flex-direction: column; padding: 2.125rem 3.5rem 0; box-sizing: border-box; }
  header { display: flex; align-items: center; gap: 2.125rem; }
  /* With many stores and consoles the bar scrolls instead of pushing search and clock off the screen. */
  .tabs { display: flex; gap: 0.375rem; min-width: 0; flex: 0 1 auto; overflow-x: auto; scrollbar-width: none; background: rgba(255, 255, 255, 0.08); backdrop-filter: blur(0.75rem); padding: 0.375rem; border-radius: 999px; }
  .tabs span { flex-shrink: 0; white-space: nowrap; padding: 0.625rem 1.375rem; border-radius: 999px; font-size: 1.125rem; color: rgba(238, 241, 247, 0.7); }
  .tabs span.on { background: #eef1f7; color: #10131c; font-weight: 600; }
  .search { margin-left: auto; flex-shrink: 0; width: 18.75rem; padding: 0.75rem 1.25rem; border-radius: 999px; background: rgba(255, 255, 255, 0.08); color: rgba(238, 241, 247, 0.55); font-size: 1.0625rem; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .search.filled { color: #eef1f7; }
  .clock { font-size: 1.125rem; color: rgba(238, 241, 247, 0.7); font-variant-numeric: tabular-nums; }
  .info { min-height: 6.5rem; padding-top: 1.75rem; }
  .info h1 { margin: 0; font-size: 2.75rem; font-weight: 600; letter-spacing: -0.03rem; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .info p { margin: 0.375rem 0 0; font-size: 1.125rem; color: rgba(238, 241, 247, 0.65); }
  .grid {
    list-style: none; margin: 0; padding: 1rem 0.75rem 3rem; flex: 1; overflow-y: auto; scrollbar-width: none;
    display: grid; grid-template-columns: repeat(6, 1fr); gap: 1.375rem; align-content: start;
  }
  .tile {
    aspect-ratio: 2 / 3; border-radius: 0.875rem; background-size: cover; background-position: center;
    box-shadow: 0 0.625rem 1.875rem rgba(0, 0, 0, 0.45); display: flex; align-items: flex-end; transition: transform 120ms ease-out;
  }
  .tile.focus { outline: 0.25rem solid #eef1f7; outline-offset: 0.3125rem; transform: scale(1.06); box-shadow: 0 0 3.75rem rgba(150, 190, 255, 0.45); }
  .tile { position: relative; }
  .star {
    position: absolute; top: 0.5rem; right: 0.5rem; width: 1.75rem; height: 1.75rem; border-radius: 50%;
    display: grid; place-items: center; font-size: 1rem; color: #ffd98a; background: rgba(10, 12, 20, 0.7);
  }
  .gen-title { padding: 0.875rem; font-size: 1.0625rem; font-weight: 600; line-height: 1.15; }
  .empty { margin-top: 3rem; font-size: 1.375rem; color: rgba(238, 241, 247, 0.65); }
  @media (prefers-reduced-motion: reduce) { .tile { transition: none; } }
</style>
