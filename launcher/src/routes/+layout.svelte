<script lang="ts">
  import "../app.css";
  import "$lib/motion.svelte";
  import "$lib/theme.svelte";
  import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
  import Overlay from "$lib/Overlay.svelte";
  import QuickPanel from "$lib/QuickPanel.svelte";

  let { children } = $props();
  // The quick menu and overlay windows load the same index.html; each shows only its own part.
  const label = getCurrentWebviewWindow().label;
</script>

{#if label === "quick"}
  <QuickPanel />
{:else if label === "overlay"}
  <Overlay />
{:else}
  {@render children()}
{/if}
