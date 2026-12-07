<script lang="ts">
  import type { Achievement, Art, Game, GameMeta } from "./api";
  import { onMount } from "svelte";
  import { getTrailer, imageUrl, type Trailer } from "./api";
  import { prefs } from "./prefs.svelte";
  import Icon from "./Icon.svelte";
  import { device } from "./device.svelte";
  import { tr } from "./i18n.svelte";
  import { storeName } from "./nav";
  import { profileLabel, type Profile } from "./profile";
  import { fanLabel, fpsLabel, type FanLevel } from "./quick";
  import { formatLastPlayed, formatPlaytime, formatSize, generatedCover } from "./format";

  let { game, art, meta, profile, fps, fan, favorite, achievements, from, starting, installed, covered, typical }: { game: Game; art: Art | undefined; meta: GameMeta | null; profile: Profile; fps: number; fan: FanLevel; favorite: boolean; achievements: Achievement[] | null; /** Place of the cover on the screen: the page grows out of it. */ from: DOMRect | null; starting: boolean; installed: boolean; /** Median play time of all owners (minutes). */ typical: number | null; /** A sheet lies on top: the trailer pauses. */ covered: boolean } = $props();

  // svelte-ignore state_referenced_locally
  const clip = from ? `inset(${from.top}px ${innerWidth - from.right}px ${innerHeight - from.bottom}px ${from.left}px round 0.75rem)` : "inset(0)";

  // The trailer starts silently once the page was open for a moment.
  let trailer = $state<Trailer | null>(null);
  let playing = $state(false);
  let video: HTMLVideoElement | undefined = $state();
  const src = $derived(trailer && ((trailer.hls && document.createElement("video").canPlayType("application/vnd.apple.mpegurl") && trailer.hls) || trailer.clip));
  onMount(() => {
    if (!prefs.trailer || game.source !== "steam") return;
    let open = true;
    const t = setTimeout(() => getTrailer(game.id).then((v) => open && (trailer = v)).catch(() => {}), 2000);
    return () => {
      open = false;
      clearTimeout(t);
    };
  });
  let away = $state(false);
  $effect(() => {
    if (!video) return;
    if (covered || starting || away) video.pause();
    else video.play().catch(() => {});
  });

  const hero = $derived(imageUrl(art?.hero ?? null));
  const logo = $derived(imageUrl(art?.logo ?? null));
  const gen = $derived(generatedCover(game.title));
  const facts = $derived(
    [
      [tr("Gespielt", "Played"), formatPlaytime(meta?.minutes ?? null)],
      [tr("Andere spielen", "Others play"), typical ? `~ ${formatPlaytime(typical)}` : ""],
      [tr("Zuletzt", "Last played"), formatLastPlayed(meta?.last_played ?? null, Date.now() / 1000)],
      [tr("Erfolge", "Achievements"), achievements ? `${achievements.filter((a) => a.unlocked).length} / ${achievements.length}` : ""],
      [tr("Größe", "Size"), formatSize(meta?.size_bytes ?? game.size_bytes)],
      game.platform ? ["System", game.platform] : ["Store", storeName(game.source)],
      [tr("Leistung", "Power"), device.supported ? profileLabel(profile) : ""],
      ["FPS", fps ? fpsLabel(fps) : ""],
      [tr("Lüfter", "Fan"), fan !== "standard" ? fanLabel(fan) : ""],
    ].filter(([, v]) => v) as [string, string][],
  );
</script>

<svelte:document onvisibilitychange={() => (away = document.hidden)} />
<div class="detail" class:starting style:--clip={clip}>
  <div class="hero" style:background-image={hero ? `url("${hero}")` : `linear-gradient(160deg, ${gen.from}, ${gen.to})`}></div>
  {#if src}
    <video bind:this={video} {src} muted loop playsinline class:playing onplaying={() => (playing = true)} onerror={() => trailer && (trailer = { hls: null, clip: trailer.hls === src ? trailer.clip : null })}></video>
  {/if}
  <div class="shade"></div>
  <div class="body">
    {#if logo}
      <img class="logo" src={logo} alt={game.title} />
    {:else}
      <h1>{game.title}</h1>
    {/if}
    {#if meta?.description}<p class="desc">{meta.description}</p>{/if}
    <div class="actions"><span class="play"><b>A</b>{!installed ? tr("Installieren", "Install") : starting ? tr("Startet …", "Starting …") : tr("Spielen", "Play")}</span>{#if favorite}<span class="fav"><Icon name="star" />{tr("Favorit", "Favorite")}</span>{/if}</div>
    <dl class="facts">
      {#each facts as [label, value]}
        <div><dt>{label}</dt><dd>{value}</dd></div>
      {/each}
    </dl>
  </div>
  <div class="keys-hint hint">
    {#if achievements}<span><b class="wide">RB</b>{tr("Erfolge", "Achievements")}</span>{/if}
    {#if installed}
      {#if device.supported}<span><b>X</b>{tr("Leistung", "Power")}</span>{/if}
      <span><b>Y</b>{favorite ? tr("Kein Favorit", "Remove favorite") : tr("Favorit", "Favorite")}</span>
    {/if}
    <span><b><Icon name="menu" /></b>{tr("Mehr", "More")}</span>
    <span><b>B</b>{tr("Zurück", "Back")}</span>
  </div>
</div>

<style>
  .detail { position: fixed; inset: 0; z-index: 2; background: var(--bg); }
  .hero { position: absolute; inset: 0; background-size: cover; background-position: center; }
  .shade {
    position: absolute; inset: 0;
    background:
      linear-gradient(90deg, rgb(from var(--bg) r g b / 0.9) 0, rgb(from var(--bg) r g b / 0.6) 32%, rgb(from var(--bg) r g b / 0) 68%),
      linear-gradient(0deg, var(--bg) 0, rgb(from var(--bg) r g b / 0.9) 9rem, rgb(from var(--bg) r g b / 0) 26rem);
  }
  /* Everything hangs off the bottom left, so the artwork stays free whatever is known about the game. */
  .body { position: absolute; left: 3.5rem; right: 3.5rem; bottom: 6rem; display: flex; flex-direction: column; align-items: flex-start; gap: 1.75rem; }
  .logo { max-width: 26rem; max-height: 10rem; object-fit: contain; object-position: left bottom; filter: drop-shadow(0 0.25rem 1.5rem rgba(0, 0, 0, 0.5)); }
  h1 { margin: 0; max-width: 44rem; font-size: 3.5rem; font-weight: 600; letter-spacing: -0.03em; line-height: 1.05; text-wrap: balance; }
  .desc {
    margin: 0; font-size: 1.1875rem; line-height: 1.5; color: var(--ink-2); max-width: 36rem;
    display: -webkit-box; -webkit-line-clamp: 3; line-clamp: 3; -webkit-box-orient: vertical; overflow: hidden;
  }
  .actions { display: flex; align-items: center; gap: 1.5rem; }
  .play {
    display: inline-flex; align-items: center; gap: 0.875rem; background: var(--focus); color: var(--on-focus); font-weight: 600;
    font-size: 1.375rem; line-height: 1.75rem; padding: 0.875rem 2.5rem 0.875rem 1.5rem; border-radius: 999px;
  }
  .play b { display: inline-grid; place-items: center; width: 1.75rem; height: 1.75rem; border-radius: 50%; background: var(--on-focus); color: var(--focus); font-size: 0.9375rem; }
  .fav { display: inline-flex; align-items: center; gap: 0.5rem; font-size: 1.125rem; font-weight: 600; color: var(--gold); }
  .facts { display: flex; gap: 2.75rem; margin: 0; }
  dt { font-size: 0.9375rem; color: var(--ink-2); }
  dd { margin: 0.125rem 0 0; font-size: 1.1875rem; font-weight: 600; white-space: nowrap; font-variant-numeric: tabular-nums; }
  .detail { animation: grow 460ms var(--ease); }
  .hero { animation: settle 1400ms var(--ease); transition: transform 2500ms ease-out; }
  .body > :global(*) { animation: rise 420ms var(--ease) backwards; }
  .body > :global(:nth-child(1)) { animation-delay: 140ms; }
  .body > :global(:nth-child(2)) { animation-delay: 190ms; }
  .body > :global(:nth-child(3)) { animation-delay: 240ms; }
  .body > :global(:nth-child(4)) { animation-delay: 290ms; }
  .hint { animation: fade 400ms 340ms ease-out backwards; transition: opacity 300ms ease-out; }
  .desc, .facts { transition: opacity 300ms ease-out; }
  .starting .hero { transform: scale(1.08); }
  .starting .desc, .starting .facts, .starting .hint { opacity: 0; }
  @keyframes grow { from { clip-path: var(--clip); } to { clip-path: inset(0 round 0); } }
  @keyframes settle { from { transform: scale(1.12); } }
  @keyframes rise { from { opacity: 0; transform: translateY(1.5rem); } }
  @keyframes fade { from { opacity: 0; } }
  video { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; opacity: 0; transition: opacity 1200ms ease-out; }
  video.playing { opacity: 1; }
  .starting video { opacity: 0; }
  .hint .wide { padding: 0 0.5rem; }
  .hint { position: absolute; bottom: 1.75rem; right: 3.5rem; font-size: 1.0625rem; }
</style>
