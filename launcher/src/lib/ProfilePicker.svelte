<script lang="ts">
  import type { PadEvent } from "./api";
  import { tr } from "./i18n.svelte";
  import { PROFILE_OPTIONS, profileLabel, sameProfile, type Profile } from "./profile";

  let { current, onpick, onclose }: { current: Profile; onpick: (p: Profile) => void; onclose: () => void } = $props();

  let focus = $state(Math.max(0, PROFILE_OPTIONS.findIndex((p) => sameProfile(p, current))));

  /** Called by the page for every pad/keyboard event while the picker is open. */
  export function handle(e: PadEvent) {
    if (e === "up") focus = Math.max(0, focus - 1);
    else if (e === "down") focus = Math.min(PROFILE_OPTIONS.length - 1, focus + 1);
    else if (e === "confirm") onpick(PROFILE_OPTIONS[focus]);
    else if (e === "back" || e === "details") onclose();
  }

  const hint = (p: Profile) =>
    typeof p === "object"
      ? tr("Manuell, feste Leistungsgrenze (PL1)", "Manual, fixed power limit (PL1)")
      : {
          default: tr("MSI-Einstellung bleibt, wie sie ist", "Keeps the MSI setting"),
          auto: tr("MSI KI-Engine regelt selbst", "Controlled by the MSI AI Engine"),
          endurance: tr("MSI-Modus Laufzeit", "MSI Endurance mode"),
        }[p];
</script>

<div class="picker" role="dialog" aria-label={tr("Leistung für dieses Spiel", "Power for this game")}>
  <h2>{tr("Leistung für dieses Spiel", "Power for this game")}</h2>
  <ul>
    {#each PROFILE_OPTIONS as p, i}
      <li class:on={i === focus} class:current={sameProfile(p, current)}>
        <span>{profileLabel(p)}</span>
        <small>{hint(p)}</small>
      </li>
    {/each}
  </ul>
  <p class="hint"><b>A</b>{tr("Wählen", "Select")} <b>B</b>{tr("Abbrechen", "Cancel")}</p>
</div>

<style>
  .picker {
    position: fixed; right: 3.5rem; top: 50%; transform: translateY(-50%); z-index: 3; width: 26rem;
    background: rgba(20, 24, 36, 0.94); backdrop-filter: blur(1.5rem); border-radius: 1.5rem; padding: 1.5rem;
    box-shadow: 0 1.5rem 4rem rgba(0, 0, 0, 0.55);
  }
  h2 { margin: 0 0 1rem; font-size: 1.375rem; font-weight: 600; }
  ul { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 0.25rem; }
  li { display: flex; justify-content: space-between; align-items: baseline; gap: 1rem; padding: 0.625rem 1rem; border-radius: 0.75rem; }
  li span { font-size: 1.125rem; font-weight: 600; }
  li small { font-size: 0.8125rem; color: rgba(238, 241, 247, 0.55); text-align: right; }
  li.current span::after { content: " ✓"; color: rgba(238, 241, 247, 0.6); }
  li.on { background: #eef1f7; color: #10131c; }
  li.on small { color: rgba(16, 19, 28, 0.6); }
  .hint { margin: 1rem 0 0; font-size: 1rem; color: rgba(238, 241, 247, 0.65); display: flex; gap: 1.25rem; align-items: center; }
  .hint b { display: inline-grid; place-items: center; width: 1.6rem; height: 1.6rem; border-radius: 50%; background: rgba(255, 255, 255, 0.14); color: #eef1f7; font-size: 0.875rem; margin-right: -0.75rem; }
</style>
