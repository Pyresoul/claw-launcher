<script lang="ts">
  // Hero of the focused game behind the header, fading into the page. Switches only after the focus rested 150 ms, then crossfades.
  let { url, tall = false }: { url: string | null; /** Whole screen (start page). */ tall?: boolean } = $props();

  let layers = $state<{ key: number; url: string | null }[]>([{ key: 0, url: null }]);
  let next = 1;

  $effect(() => {
    const target = url;
    const t = setTimeout(() => {
      if (layers[layers.length - 1].url === target) return;
      layers = [...layers.slice(-1), { key: next++, url: target }];
    }, 150);
    return () => clearTimeout(t);
  });
</script>

<div class="backdrop" class:tall aria-hidden="true">
  {#each layers as layer (layer.key)}
    <div class="layer" style:background-image={layer.url ? `url("${layer.url}")` : "none"}></div>
  {/each}
  <div class="veil"></div>
</div>

<style>
  .backdrop { position: fixed; inset: 0; overflow: hidden; background: var(--bg); z-index: 0; }
  .layer {
    position: absolute; inset: 0 0 auto; height: 30rem; background-color: var(--bg); background-size: cover; background-position: center 25%;
    animation: fade-in 400ms ease-out;
  }
  .veil {
    position: absolute; inset: 0;
    background:
      linear-gradient(180deg, rgb(from var(--bg) r g b / 0.76) 0, rgb(from var(--bg) r g b / 0.62) 8rem, rgb(from var(--bg) r g b / 0.88) 18rem, var(--bg) 29rem),
      linear-gradient(90deg, rgb(from var(--bg) r g b / 0.8) 0, rgb(from var(--bg) r g b / 0) 60%);
  }
  .tall .layer { height: 100%; background-position: center; }
  .tall .veil {
    background:
      linear-gradient(180deg, rgb(from var(--bg) r g b / 0.76) 0, rgb(from var(--bg) r g b / 0) 14rem),
      linear-gradient(90deg, rgb(from var(--bg) r g b / 0.88) 0, rgb(from var(--bg) r g b / 0.55) 34%, rgb(from var(--bg) r g b / 0) 70%),
      linear-gradient(0deg, var(--bg) 0, rgb(from var(--bg) r g b / 0.88) 15rem, rgb(from var(--bg) r g b / 0) 32rem);
  }
  @keyframes fade-in { from { opacity: 0; } }
</style>
