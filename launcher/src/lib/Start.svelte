<script lang="ts">
  import { imageUrl, type Achievement, type Art, type Game, type GameMeta, type PadEvent } from "./api";
  import { formatLastPlayed, formatPlaytime, generatedCover } from "./format";
  import Icon from "./Icon.svelte";
  import { tr } from "./i18n.svelte";

  let { games, art, meta, achievements, launching, onfocusgame, onplay, onopen, onrandom, onstats }: {
    /** Recently played, newest first. */
    games: Game[]; art: Record<string, Art>; meta: Record<string, GameMeta>; achievements: Record<string, Achievement[] | null>; launching: boolean;
    onfocusgame: (g: Game) => void; onplay: (g: Game) => void; onopen: (g: Game) => void; onrandom: () => void; onstats: () => void;
  } = $props();

  let index = $state(0);
  let action = $state(-1); // -1 = the games have the focus, else one of the two buttons
  const game = $derived(games[Math.min(index, games.length - 1)]);
  const logo = $derived(imageUrl(art[game?.id]?.logo ?? null));
  const list = $derived(achievements[game?.id] ?? null);
  const next = $derived((list ?? []).filter((a) => !a.unlocked && !a.hidden).slice(0, 3));
  const line = $derived.by(() => {
    const m = meta[game?.id];
    const played = formatPlaytime(m?.minutes ?? null);
    const last = formatLastPlayed(m?.last_played ?? null, Date.now() / 1000);
    return [last && `${tr("Zuletzt", "Last played")} ${last}`, played && `${played} ${tr("gespielt", "played")}`, list && tr(`${list.filter((a) => a.unlocked).length} von ${list.length} Erfolgen`, `${list.filter((a) => a.unlocked).length} of ${list.length} achievements`)].filter(Boolean).join(", ");
  });

  $effect(() => {
    if (game) onfocusgame(game);
  });

  /** Pad input while the tab is shown (called by the page). */
  export function handle(e: PadEvent) {
    if (!game) return;
    if (e === "down") action = Math.max(0, action);
    else if (e === "up" || e === "back") action = -1;
    else if (e === "left") action < 0 ? (index = Math.max(0, index - 1)) : (action = 0);
    else if (e === "right") action < 0 ? (index = Math.min(games.length - 1, index + 1)) : (action = 1);
    else if (e === "details") onopen(game);
    else if (e === "confirm") action < 0 ? onplay(game) : action === 0 ? onrandom() : onstats();
  }
</script>

{#if game}
  <div class="start">
    {#key game.id}
      <div class="now">
        {#if logo}<img class="logo" src={logo} alt={game.title} />{:else}<h1>{game.title}</h1>{/if}
        <p>{line}</p>
        {#if next.length}
          <ul class="next">
            {#each next as a}<li>{#if a.icon}<img src={a.icon} alt="" />{/if}<span><b>{a.name}</b>{a.description}</span></li>{/each}
          </ul>
        {/if}
      </div>
    {/key}
    <div class="row">
      {#each games as g, i (g.id)}
        {@const cover = imageUrl(art[g.id]?.cover ?? null)}
        {@const gen = generatedCover(g.title)}
        <div class="tile-base cover" class:focus={i === index && action < 0} class:current={i === index} style:background-image={cover ? `url("${cover}")` : `linear-gradient(160deg, ${gen.from}, ${gen.to})`}></div>
      {/each}
    </div>
    <footer>
      <div class="buttons">
        <span class:on={action === 0}><Icon name="dice" />{tr("Was soll ich spielen?", "What should I play?")}</span>
        <span class:on={action === 1}><Icon name="chart" />{tr("Statistik", "Statistics")}</span>
      </div>
      <div class="keys-hint">
        <span><b>A</b>{action >= 0 ? tr("Öffnen", "Open") : launching ? tr("Startet …", "Starting …") : tr("Weiterspielen", "Continue")}</span>
        {#if action < 0}<span><b>X</b>{tr("Spielseite", "Game page")}</span>{/if}
      </div>
    </footer>
  </div>
{/if}

<style>
  .start { flex: 1; min-height: 0; display: flex; flex-direction: column; justify-content: flex-end; }
  .now { animation: rise 380ms var(--ease); }
  @keyframes rise { from { opacity: 0; transform: translateY(1rem); } }
  .logo { display: block; max-width: 26rem; max-height: 9rem; object-fit: contain; object-position: left bottom; filter: drop-shadow(0 0.25rem 1.5rem rgba(0, 0, 0, 0.5)); }
  h1 { margin: 0; max-width: 44rem; font-size: 3.5rem; font-weight: 600; letter-spacing: -0.03em; line-height: 1.05; text-wrap: balance; }
  .now p { margin: 1rem 0 0; font-size: 1.1875rem; color: var(--ink-2); }
  .next { list-style: none; margin: 1.25rem 0 0; padding: 0; display: flex; gap: 2rem; }
  .next li { display: flex; align-items: center; gap: 0.75rem; width: 17rem; min-width: 0; }
  .next img { width: 2.75rem; height: 2.75rem; border-radius: 0.375rem; flex-shrink: 0; }
  .next span { min-width: 0; font-size: 0.9375rem; line-height: 1.35; color: var(--ink-2); display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
  .next b { display: block; font-size: 1rem; font-weight: 600; color: var(--ink); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .row { display: flex; gap: 1.25rem; margin-top: 2rem; }
  .cover { width: 7.75rem; aspect-ratio: 2 / 3; background-size: cover; background-position: center; }
  .cover:not(.focus) { box-shadow: 0 0 0 1px var(--line); }
  .cover.current:not(.focus) { box-shadow: 0 0 0 0.125rem var(--ink-2); }
  footer { display: flex; align-items: center; justify-content: space-between; height: 5.5rem; font-size: 1.0625rem; }
  .buttons { display: flex; gap: 0.75rem; margin-left: -1.25rem; }
  .buttons span { display: inline-flex; align-items: center; gap: 0.625rem; padding: 0.625rem 1.25rem; border-radius: 999px; font-weight: 600; color: var(--ink-2); }
  .buttons span.on { background: var(--focus); color: var(--on-focus); }
</style>
