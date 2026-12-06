<script lang="ts">
  // Blurred hero of the focused game. Switches only after the focus rested 150 ms, then crossfades.
  let { url }: { url: string | null } = $props();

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

<div class="backdrop" aria-hidden="true">
  {#each layers as layer (layer.key)}
    <div class="layer" style:background-image={layer.url ? `url("${layer.url}")` : "none"}></div>
  {/each}
  <div class="veil"></div>
</div>

<style>
  .backdrop { position: fixed; inset: 0; overflow: hidden; background: #0d1017; z-index: 0; }
  .layer {
    position: absolute; inset: -2.5rem;
    background-size: cover; background-position: center;
    filter: blur(3rem) saturate(1.3); opacity: 0.55;
    animation: fade-in 400ms ease-out;
  }
  .veil { position: absolute; inset: 0; background: linear-gradient(180deg, rgba(10, 12, 20, 0.35) 0%, rgba(10, 12, 20, 0.85) 70%); }
  @keyframes fade-in { from { opacity: 0; } to { opacity: 0.55; } }
  @media (prefers-reduced-motion: reduce) { .layer { animation: none; } }
</style>
