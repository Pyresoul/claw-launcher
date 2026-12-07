<script lang="ts">
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { onMount } from "svelte";
  import { applyCommunity, communityProfile, getFps, getFreeze, getHz, getProfile, setFreeze, steamDialog, type Collections, type Game, type PadEvent, type Preset } from "./api";
  import Icon from "./Icon.svelte";
  import { errText, tr } from "./i18n.svelte";
  import Keyboard from "./Keyboard.svelte";
  import { presetText, shareUrl, suggested, toggleIn } from "./collections";

  let { game, installed, hidden, collections, oncover, onhide, oncollections, onapplied, onnotice, onclose }: {
    game: Game; installed: boolean; hidden: boolean; collections: Collections;
    oncover: () => void; onhide: () => void; oncollections: (all: Collections) => void; /** Community settings were taken over. */ onapplied: () => void; onnotice: (text: string) => void; onclose: () => void;
  } = $props();

  let focus = $state(0);
  let page = $state<"main" | "collections" | "name">("main");
  let name = $state("");
  let keyboard: Keyboard | undefined = $state();
  /** undefined = still reading, null = not possible. */
  let freeze = $state<boolean | null | undefined>(undefined);
  let preset = $state<Preset | null>(null);

  const fail = (err: unknown) => onnotice(errText(err));
  type Entry = { label: string; value?: string; checked?: boolean; run?: () => void };
  const mine = $derived(Object.keys(collections).filter((n) => collections[n].includes(game.id)));

  const main: Entry[] = $derived([
    { label: tr("Cover ändern", "Change cover"), run: oncover },
    ...(installed
      ? ([
          { label: tr("Sammlungen", "Collections"), value: mine.join(", "), run: () => { page = "collections"; focus = 0; } },
          { label: hidden ? tr("Einblenden", "Unhide") : tr("Ausblenden", "Hide"), run: onhide },
          {
            label: tr("In der Bibliothek einfrieren", "Freeze in the library"),
            value: freeze === undefined ? "" : freeze === null ? tr("Nicht möglich (Anti-Cheat)", "Not possible (anti-cheat)") : freeze ? tr("An", "On") : tr("Aus", "Off"),
            run: typeof freeze === "boolean" ? toggleFreeze : undefined,
          },
          ...(preset ? [{ label: tr("Community-Profil nutzen", "Use community profile"), value: presetText(preset), run: takePreset }] : []),
        ] as Entry[])
      : []),
    ...(installed && game.source === "steam" ? [{ label: tr("Mein Profil teilen", "Share my profile"), value: tr("öffnet GitHub", "opens GitHub"), run: share }] : []),
    { label: tr("Spieldauer nachsehen", "Look up game length"), value: "HowLongToBeat", run: () => open(`https://howlongtobeat.com/?q=${encodeURIComponent(game.title)}`) },
    ...(installed && game.source === "steam" ? [{ label: tr("Deinstallieren", "Uninstall"), value: tr("Steam fragt nach", "Steam asks first"), run: () => { steamDialog(game.id, true).catch(fail); onclose(); } }] : []),
  ]);
  const entries: Entry[] = $derived(
    page === "main"
      ? main
      : [
          ...suggested(collections).map((n) => ({ label: n, checked: mine.includes(n), run: () => oncollections(toggleIn(collections, n, game.id)) })),
          { label: tr("Neue Sammlung …", "New collection …"), run: () => { name = ""; page = "name"; } },
        ],
  );

  function open(url: string) {
    openUrl(url).catch(fail);
    onclose();
  }

  function toggleFreeze() {
    const on = !freeze;
    setFreeze(game.id, on).then(() => (freeze = on)).catch(fail);
  }

  function takePreset() {
    applyCommunity(game.id)
      .then(() => {
        onapplied();
        onnotice(tr("Community-Profil übernommen, gilt ab dem nächsten Start", "Community profile taken over, applies from the next launch"));
        onclose();
      })
      .catch(fail);
  }

  async function share() {
    try {
      const [profile, fps, hz] = await Promise.all([getProfile(game.id), getFps(game.id), getHz(game.id)]);
      const mine: Preset = { watts: typeof profile === "object" ? profile.manual : 0, fps, hz };
      if (!mine.watts && !mine.fps && !mine.hz) return onnotice(tr("Für dieses Spiel ist noch nichts eingestellt", "Nothing is set for this game yet"));
      open(shareUrl(game, mine));
    } catch (err) {
      fail(err);
    }
  }

  /** Pad input while the menu is open (called by the page). */
  export function handle(e: PadEvent) {
    if (page === "name") return keyboard?.handle(e);
    if (e === "up") focus = Math.max(0, focus - 1);
    else if (e === "down") focus = Math.min(entries.length - 1, focus + 1);
    else if (e === "confirm") entries[focus]?.run?.();
    else if (e === "back" && page === "collections") {
      page = "main";
      focus = 1;
    } else if (e === "back" || e === "menu") onclose();
  }

  function named() {
    page = "collections";
    const n = name.trim().replace(/^./, (c) => c.toUpperCase());
    if (n && !collections[n]?.includes(game.id)) oncollections(toggleIn(collections, n, game.id));
  }

  $effect(() => {
    document.getElementById(`more-${focus}`)?.scrollIntoView({ block: "nearest" });
  });

  onMount(() => {
    if (!installed) return;
    getFreeze(game.id).then((f) => (freeze = f)).catch(() => (freeze = null));
    communityProfile(game.id).then((p) => (preset = p)).catch(() => {});
  });
</script>

{#if page === "name"}
  <Keyboard bind:this={keyboard} query={name} placeholder={tr("Name der Sammlung", "Name of the collection")} onchange={(q) => (name = q)} onclose={named} />
{:else}
  <div class="more" role="dialog" aria-label={game.title}>
    <h2>{page === "main" ? game.title : tr("Sammlungen", "Collections")}</h2>
    <ul>
      {#each entries as entry, i}
        <li id="more-{i}" class:on={i === focus}><span>{entry.label}</span>{#if entry.checked}<Icon name="check" />{:else if entry.value}<small>{entry.value}</small>{/if}</li>
      {/each}
    </ul>
    <div class="keys-hint hint"><span><b>A</b>{tr("Wählen", "Select")}</span><span><b>B</b>{tr("Zurück", "Back")}</span></div>
  </div>
{/if}

<style>
  .more {
    position: fixed; z-index: 3; box-sizing: border-box; background: var(--panel); border: 1px solid var(--line); border-radius: 1.5rem; padding: 1.5rem; box-shadow: 0 2rem 5rem rgba(0, 0, 0, 0.6);
    right: 3.5rem; bottom: 5rem; width: 31rem; max-height: 40rem; display: flex; flex-direction: column; animation: pop 260ms var(--ease);
  }
  @keyframes pop { from { opacity: 0; transform: translateY(2rem); } }
  h2 { margin: 0 0 1rem; padding: 0 1rem; font-size: 1.375rem; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; flex-shrink: 0; }
  ul { list-style: none; margin: 0; padding: 0; overflow-y: auto; scrollbar-width: none; }
  li { display: flex; justify-content: space-between; align-items: center; gap: 1rem; padding: 0.6875rem 1rem; border-radius: 0.75rem; font-size: 1.125rem; }
  li span { font-weight: 600; white-space: nowrap; }
  li small { min-width: 0; font-size: 0.9375rem; color: var(--ink-2); text-align: right; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  li.on { background: var(--focus); color: var(--on-focus); }
  li.on small { color: var(--on-focus-2); }
  .hint { margin: 1.25rem 1rem 0; font-size: 1.0625rem; flex-shrink: 0; }
</style>
