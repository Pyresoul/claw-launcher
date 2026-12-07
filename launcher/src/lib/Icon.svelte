<script lang="ts">
  const PATHS = {
    star: "M12 3.2l2.7 5.6 6.1.8-4.5 4.2 1.1 6.1L12 17l-5.4 2.9 1.1-6.1L3.2 9.6l6.1-.8z",
    play: "M8 5.2v13.6L19 12z",
    check: "M5 12.5l4.5 4.5L19 7.5",
    dice: "M5 4h14a1 1 0 011 1v14a1 1 0 01-1 1H5a1 1 0 01-1-1V5a1 1 0 011-1zM8.5 8.5v.01M15.5 8.5v.01M12 12v.01M8.5 15.5v.01M15.5 15.5v.01",
    chart: "M5 20v-7M12 20V5M19 20v-11",
    menu: "M5 8h14M5 12h14M5 16h14",
    erase: "M9 6h11v12H9l-6-6zM12.5 10l4 4M16.5 10l-4 4",
  };
  let { name }: { name: keyof typeof PATHS } = $props();
  const solid = $derived(name === "star" || name === "play");
</script>

<svg viewBox="0 0 24 24" aria-hidden="true" fill={solid ? "currentColor" : "none"} stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d={PATHS[name]} /></svg>

<style>
  svg { display: block; width: 1em; height: 1em; }
</style>
