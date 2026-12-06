<script lang="ts">
  import type { Art, Game, GameMeta } from "./api";
  import { imageUrl } from "./api";
  import { device } from "./device.svelte";
  import { tr } from "./i18n.svelte";
  import { storeName } from "./nav";
  import { profileLabel, type Profile } from "./profile";
  import { fanLabel, fpsLabel, type FanLevel } from "./quick";
  import { formatLastPlayed, formatPlaytime, formatSize, generatedCover } from "./format";

  let { game, art, meta, profile, fps, fan, favorite, hidden }: { game: Game; art: Art | undefined; meta: GameMeta | null; profile: Profile; fps: number; fan: FanLevel; favorite: boolean; hidden: boolean } = $props();

  const hero = $derived(imageUrl(art?.hero ?? null));
  const logo = $derived(imageUrl(art?.logo ?? null));
  const gen = $derived(generatedCover(game.title));
  const facts = $derived(
    [
      [tr("Gespielt", "Played"), formatPlaytime(meta?.minutes ?? null)],
      [tr("Zuletzt", "Last played"), formatLastPlayed(meta?.last_played ?? null, Date.now() / 1000)],
      [tr("Größe", "Size"), formatSize(meta?.size_bytes ?? game.size_bytes)],
      game.platform ? ["System", game.platform] : ["Store", storeName(game.source)],
      [tr("Leistung", "Power"), device.supported ? profileLabel(profile) : ""],
      ["FPS", fps ? fpsLabel(fps) : ""],
      [tr("Lüfter", "Fan"), fan !== "standard" ? fanLabel(fan) : ""],
    ].filter(([, v]) => v) as [string, string][],
  );
</script>

<div class="detail">
  <div class="hero" style:background-image={hero ? `url("${hero}")` : `linear-gradient(160deg, ${gen.from}, ${gen.to})`}></div>
  <div class="shade"></div>
  <div class="back">‹ {tr("Alle Spiele", "All games")}</div>
  <div class="body">
    {#if logo}
      <img class="logo" src={logo} alt={game.title} />
    {:else}
      <h1>{game.title}</h1>
    {/if}
    {#if meta?.description}<p class="desc">{meta.description}</p>{/if}
    <dl class="facts">
      {#each facts as [label, value]}
        <div><dt>{label}</dt><dd>{value}</dd></div>
      {/each}
    </dl>
    <div class="actions"><span class="play"><b>A</b>{tr("Spielen", "Play")}</span>{#if favorite}<span class="fav">{tr("Favorit", "Favorite")}</span>{/if}</div>
  </div>
  <div class="hint">{#if device.supported}<span><b>X</b>{tr("Leistung", "Power")}</span> {/if}<span><b>Y</b>{favorite ? tr("Kein Favorit", "Remove favorite") : tr("Favorit", "Favorite")}</span> <span><b class="menu">&#9776;</b>{hidden ? tr("Einblenden", "Unhide") : tr("Ausblenden", "Hide")}</span> <span><b>B</b>{tr("Zurück", "Back")}</span></div>
</div>

<style>
  .detail { position: fixed; inset: 0; z-index: 2; background: #0d1017; }
  .hero { position: absolute; inset: 0; background-size: cover; background-position: center; }
  .shade {
    position: absolute; inset: 0;
    background:
      linear-gradient(90deg, rgba(10, 12, 20, 0.92) 0%, rgba(10, 12, 20, 0.65) 45%, rgba(10, 12, 20, 0) 75%),
      linear-gradient(0deg, rgba(10, 12, 20, 0.9) 0%, rgba(10, 12, 20, 0) 45%);
  }
  .back { position: absolute; top: 2.5rem; left: 4.375rem; font-size: 1.125rem; color: rgba(238, 241, 247, 0.7); }
  .body { position: absolute; left: 4.375rem; top: 7.5rem; width: 37.5rem; display: flex; flex-direction: column; gap: 1.625rem; }
  .logo { max-width: 26.25rem; max-height: 9.375rem; object-fit: contain; object-position: left center; align-self: flex-start; }
  h1 { margin: 0; font-size: 3.5rem; font-weight: 600; letter-spacing: -0.06rem; line-height: 1.05; }
  .desc {
    margin: 0; font-size: 1.1875rem; line-height: 1.5; color: rgba(238, 241, 247, 0.78); max-width: 35rem;
    display: -webkit-box; -webkit-line-clamp: 5; line-clamp: 5; -webkit-box-orient: vertical; overflow: hidden;
  }
  .facts { display: flex; gap: 2.5rem; margin: 0; }
  dt { font-size: 1rem; color: rgba(238, 241, 247, 0.6); }
  dd { margin: 0.25rem 0 0; font-size: 1.5rem; font-weight: 600; white-space: nowrap; }
  .play {
    display: inline-flex; align-items: center; gap: 0.875rem; background: #eef1f7; color: #10131c; font-weight: 700;
    font-size: 1.5rem; padding: 1rem 2.5rem; border-radius: 999px; box-shadow: 0 0 3.125rem rgba(150, 190, 255, 0.45);
  }
  .play b { display: inline-grid; place-items: center; width: 1.875rem; height: 1.875rem; border-radius: 50%; background: #10131c; color: #eef1f7; font-size: 0.9375rem; }
  .actions { display: flex; align-items: center; gap: 1.25rem; }
  .fav { font-size: 1.125rem; font-weight: 600; color: #ffd98a; }
  .fav::before { content: "\2605  "; }
  .hint b.menu { font-size: 0.8125rem; }
  .hint { position: absolute; bottom: 1.75rem; right: 3.5rem; font-size: 1.0625rem; color: rgba(238, 241, 247, 0.7); }
  .hint span + span { margin-left: 1.5rem; }
  .hint b { display: inline-grid; place-items: center; width: 1.75rem; height: 1.75rem; border-radius: 50%; background: rgba(255, 255, 255, 0.14); color: #eef1f7; font-size: 0.9375rem; margin-right: 0.5rem; }
</style>
