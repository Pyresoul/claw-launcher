<script lang="ts">
  import type { PadEvent } from "./api";
  import Icon from "./Icon.svelte";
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
      ? ""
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
      <li class:on={i === focus}>
        <span class="name">{profileLabel(p)}{#if sameProfile(p, current)}<Icon name="check" />{/if}</span>
        <small>{hint(p)}</small>
      </li>
    {/each}
  </ul>
  <div class="keys-hint hint"><span><b>A</b>{tr("Wählen", "Select")}</span><span><b>B</b>{tr("Abbrechen", "Cancel")}</span></div>
</div>

<style>
  @keyframes pop { from { opacity: 0; transform: translateY(-50%) translateX(2rem); } }
  .picker {
    position: fixed; z-index: 3; box-sizing: border-box; background: var(--panel); border: 1px solid var(--line); border-radius: 1.5rem; padding: 1.5rem; box-shadow: 0 2rem 5rem rgba(0, 0, 0, 0.6);
    right: 3.5rem; top: 50%; transform: translateY(-50%); animation: pop 260ms var(--ease); width: 30rem;
  }
  h2 { margin: 0 0 1rem; padding: 0 1rem; font-size: 1.375rem; font-weight: 600; }
  ul { list-style: none; margin: 0; padding: 0; }
  li { display: flex; justify-content: space-between; align-items: center; gap: 1rem; padding: 0.625rem 1rem; border-radius: 0.75rem; }
  .name { display: inline-flex; align-items: center; gap: 0.5rem; font-size: 1.125rem; font-weight: 600; white-space: nowrap; }
  li small { font-size: 0.9375rem; color: var(--ink-2); text-align: right; }
  li.on { background: var(--focus); color: var(--on-focus); }
  li.on small { color: var(--on-focus-2); }
  .hint { margin: 1.25rem 1rem 0; font-size: 1.0625rem; }
</style>
