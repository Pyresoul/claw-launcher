<script lang="ts">
  import { onMount, tick } from "svelte";
  import {
    checkEmulatorUpdates, getArt, getFan, getFps, getLibrary, getMeta, imageUrl, installEmulator, launchEmulator, launchGame,
    listEmulators, onEmuProgress, onGameEvent, onPad, reportReady, rescan,
    getProfile, onPowerNotice, setProfile, getMarks, setMark, checkUpdate, installUpdate,
    type Art, type Marks, type EmuProgress, type EmuStatus, type Game, type GameMeta, type PadEvent,
  } from "$lib/api";
  import Backdrop from "$lib/Backdrop.svelte";
  import Detail from "$lib/Detail.svelte";
  import Emulators from "$lib/Emulators.svelte";
  import Settings from "$lib/Settings.svelte";
  import Captures from "$lib/Captures.svelte";
  import { emuAction, emuUpdate } from "$lib/emu";
  import Home from "$lib/Home.svelte";
  import Keyboard from "$lib/Keyboard.svelte";
  import ProfilePicker from "$lib/ProfilePicker.svelte";
  import type { Profile } from "$lib/profile";
  import type { FanLevel } from "$lib/quick";
  import { formatLastPlayed } from "$lib/format";
  import { device } from "$lib/device.svelte";
  import { errText, tr } from "$lib/i18n.svelte";
  import { NO_MARKS, moveFocus, nextTab, refocus, storeName, tabsFor, visibleGames, type Tab } from "$lib/nav";
  import { createRequester } from "$lib/requests";

  const COLS = 6;

  let games = $state<Game[]>([]);
  let tab = $state<Tab>("all");
  let query = $state("");
  let focusId = $state<string | null>(null);
  let view = $state<"home" | "detail" | "search" | "profile">("home");
  let profiles = $state<Record<string, Profile>>({});
  let fpsLimits = $state<Record<string, number>>({});
  let fanLevels = $state<Record<string, FanLevel>>({});
  let picker: ProfilePicker | undefined = $state();
  // The window hides right after a launch, so a profile warning is shown when the launcher returns.
  let launchWarning: string | null = null;
  let launching = false;
  let art = $state<Record<string, Art>>({});
  let meta = $state<Record<string, GameMeta>>({});
  let notice = $state("");
  let keyboard: Keyboard | undefined = $state();
  let settings: Settings | undefined = $state();
  let captures: Captures | undefined = $state();
  let marks = $state<Marks>(NO_MARKS);
  let updateVersion: string | null = null;
  const favorites = $derived(new Set(marks.favorites));
  const loadMarks = () => getMarks().then((m) => (marks = m)).catch(() => {});
  /** Y on the detail page: favorite on/off; Menu: hide/show (a hidden game leaves the list, so back to the grid). */
  function toggleMark(id: string, mark: "favorite" | "hidden") {
    const key = mark === "favorite" ? "favorites" : "hidden";
    const on = !marks[key].includes(id);
    marks = { ...marks, [key]: on ? [...marks[key], id] : marks[key].filter((x) => x !== id) };
    if (mark === "hidden") {
      view = "home";
      notice = on ? tr("Ausgeblendet. Wieder einblenden im Tab Ausgeblendet", "Hidden. Unhide it in the Hidden tab") : tr("Wieder eingeblendet", "Visible again");
    }
    setMark(id, mark, on).catch((err) => {
      notice = errText(err);
      loadMarks();
    });
  }

  const tabs = $derived(tabsFor(games, marks));
  const currentTab = $derived(tabs.includes(tab) ? tab : "all");
  const list = $derived(visibleGames(games, currentTab, query, marks));

  // Emulators tab: local list at once, GitHub update check once per session (cached 6 h in the backend).
  let emus = $state<EmuStatus[]>([]);
  let emuFocus = $state(0);
  let progress = $state<Record<string, EmuProgress>>({});
  let emusLoaded = false;
  $effect(() => {
    if (currentTab !== "emulators" || emusLoaded) return;
    emusLoaded = true;
    listEmulators().then((l) => (emus = l));
    checkEmulatorUpdates().then((r) => {
      if (r.emulators.length) emus = r.emulators;
      if (r.error) notice = errText(r.error);
    });
  });
  /** A: start or install; X (update = true): update an installed emulator. */
  function runEmu(s: EmuStatus | undefined, update = false) {
    if (!s || progress[s.id]) return;
    const action = emuAction(s, false);
    if (update ? emuUpdate(s) : action.kind === "install") {
      notice = "";
      progress[s.id] = { id: s.id, done: 0, total: 0 };
      installEmulator(s.id)
        .then((updated) => (emus = emus.map((x) => (x.id === updated.id ? updated : x))))
        .catch((err) => (notice = `${s.name}: ${errText(err)}`))
        .finally(() => delete progress[s.id]);
    } else if (!update && action.kind === "launch") {
      launchEmulator(s.id).catch((err) => (notice = errText(err)));
    }
  }
  const focus = $derived(refocus(focusId, list));
  const focused = $derived(list[focus] as Game | undefined);
  const subtitle = $derived.by(() => {
    if (!focused) return "";
    const last = formatLastPlayed(meta[focused.id]?.last_played ?? null, Date.now() / 1000);
    const where = focused.platform ?? storeName(focused.source);
    return last ? `${where}, ${tr("zuletzt gespielt", "last played")} ${last}` : where;
  });

  // Images and infos load lazily: focused game first, then the visible list. Never before report_ready.
  // Each game is asked at most once per session (meta again after it was played).
  const arts = createRequester(getArt, (id, a) => (art[id] = a));
  const metas = createRequester(getMeta, (id, m) => (meta[id] = m));
  let ready = $state(false);
  $effect(() => {
    if (!ready || !focused) return;
    const id = focused.id;
    // Only once the focus rested, so holding the D-pad does not fire a request per game passed.
    const t = setTimeout(() => {
      arts.request(id);
      metas.request(id);
    }, 150);
    return () => clearTimeout(t);
  });
  async function loadAllArt(ids: string[]) {
    // Small concurrency: the CDN downloads must not starve the UI.
    const queue = [...ids];
    const worker = async () => {
      for (let id = queue.shift(); id; id = queue.shift()) await arts.request(id);
    };
    await Promise.all([worker(), worker(), worker()]);
  }

  function setFocusIndex(i: number) {
    focusId = list[i]?.id ?? null;
  }

  function handle(e: PadEvent) {
    if (view === "search") return keyboard?.handle(e);
    if (view === "profile") return picker?.handle(e);
    if (view === "detail") {
      if (e === "confirm" && focused) {
        notice = "";
        if (launching) return;
        launching = true;
        launchGame(focused.id)
          .then((warning) => (launchWarning = warning))
          .catch((err) => (notice = errText(err)))
          .finally(() => (launching = false));
      } else if (e === "details" && device.supported) view = "profile";
      else if (e === "search" && focused) toggleMark(focused.id, "favorite");
      else if (e === "menu" && focused) toggleMark(focused.id, "hidden");
      else if (e === "back") view = "home";
      return;
    }
    if (e === "prev_source" || e === "next_source") {
      tab = nextTab(tabs, currentTab, e === "prev_source" ? -1 : 1);
      return;
    }
    if (currentTab === "settings") return settings?.handle(e);
    if (currentTab === "captures") return captures?.handle(e);
    if (currentTab === "emulators") {
      if (e === "up" || e === "down" || e === "left" || e === "right") emuFocus = Math.max(0, moveFocus(emuFocus, e, emus.length, COLS));
      else if (e === "confirm") runEmu(emus[emuFocus]);
      else if (e === "details") runEmu(emus[emuFocus], true);
      return;
    }
    if (e === "menu" && updateVersion) {
      const version = updateVersion;
      updateVersion = null; // one download at a time; a failure offers it again
      notice = tr(`Update ${version} wird geladen. Bitte die Windows-Abfrage bestätigen`, `Downloading update ${version}. Please confirm the Windows prompt`);
      installUpdate().catch((err) => {
        notice = errText(err);
        updateVersion = version;
      });
      return;
    }
    if (e === "up" || e === "down" || e === "left" || e === "right") setFocusIndex(moveFocus(focus, e, list.length, COLS));
    else if (e === "search") view = "search";
    else if (e === "confirm" && focused) {
      // Pin the game: a rescan reordering the list must not swap the open detail page (and the A launch).
      focusId = focused.id;
      metas.request(focused.id);
      const gid = focused.id;
      getProfile(gid).then((p) => (profiles[gid] = p)).catch(() => {});
      getFps(gid).then((f) => (fpsLimits[gid] = f)).catch(() => {});
      getFan(gid).then((f) => (fanLevels[gid] = f)).catch(() => {});
      view = "detail";
    } else if (e === "back" && query) query = "";
  }

  const KEYS: Record<string, PadEvent> = {
    ArrowLeft: "left", ArrowRight: "right", ArrowUp: "up", ArrowDown: "down",
    Enter: "confirm", Escape: "back", q: "prev_source", e: "next_source", "/": "search", Backspace: "details",
  };
  function onKey(ev: KeyboardEvent) {
    const mapped = KEYS[ev.key];
    if (mapped) {
      ev.preventDefault();
      handle(mapped);
    }
  }

  onMount(() => {
    const unlisten = [
      onPad(handle),
      onPowerNotice((text) => (notice = errText(text))),
      onGameEvent("game-ended", (id) => {
        notice = errText(launchWarning ?? "");
        launchWarning = null;
        metas.forget(id);
        metas.request(id);
        loadMarks();
      }),
      onGameEvent("launch-timeout", () => (notice = tr("Spiel startet nicht? View + Menü gedrückt halten bringt dich jederzeit zurück.", "Game not starting? Hold View + Menu to come back at any time."))),
      onEmuProgress((p) => {
        if (progress[p.id]) progress[p.id] = p;
      }),
    ];
    getLibrary().then(async (cached) => {
      games = cached;
      await tick();
      reportReady(Date.now());
      ready = true;
      const report = await rescan();
      games = report.games;
      if (report.errors.length) notice = report.errors.map((e) => `${e.source}: ${errText(e.message)}`).join(" | ");
      loadMarks();
      checkUpdate()
        .then((v) => {
          updateVersion = v;
          if (v && !notice) notice = tr(`Update ${v} verfügbar: Menü-Taste installiert es`, `Update ${v} available: the Menu button installs it`);
        })
        .catch(() => {});
      loadAllArt(visibleGames(games, "all", "").map((g) => g.id));
    });
    return () => unlisten.forEach((p) => p.then((f) => f()));
  });
</script>

<svelte:window onkeydown={onKey} />

<Backdrop url={currentTab !== "emulators" && currentTab !== "settings" && currentTab !== "captures" && focused ? imageUrl(art[focused.id]?.hero ?? null) : null} />
{#if currentTab === "settings"}
  <Home games={[]} focus={-1} {tabs} tab={currentTab} {query} {art} subtitle="">
    <Settings bind:this={settings} />
  </Home>
{:else if currentTab === "captures"}
  <Home games={[]} focus={-1} {tabs} tab={currentTab} {query} {art} subtitle="">
    <Captures bind:this={captures} />
  </Home>
{:else if currentTab === "emulators"}
  <Home games={[]} focus={-1} {tabs} tab={currentTab} {query} {art} subtitle="">
    <Emulators emulators={emus} focus={emuFocus} {progress} />
  </Home>
{:else}
  <Home games={list} {focus} {tabs} tab={currentTab} {query} {art} {subtitle} {favorites} />
{/if}
{#if view === "detail" && focused}
  <Detail game={focused} art={art[focused.id]} meta={meta[focused.id] ?? null} profile={profiles[focused.id] ?? "default"} fps={fpsLimits[focused.id] ?? 0} fan={fanLevels[focused.id] ?? "standard"} favorite={favorites.has(focused.id)} hidden={marks.hidden.includes(focused.id)} />
{/if}
{#if view === "profile" && focused}
  {@const gameId = focused.id}
  <ProfilePicker
    bind:this={picker}
    current={profiles[gameId] ?? "default"}
    onpick={(p) => {
      setProfile(gameId, p)
        .then(() => (profiles[gameId] = p))
        .catch((err) => (notice = errText(err)));
      view = "detail";
    }}
    onclose={() => (view = "detail")}
  />
{/if}
{#if view === "search"}
  <Keyboard bind:this={keyboard} {query} onchange={(q) => (query = q)} onclose={() => (view = "home")} />
{/if}
{#if notice}<p class="notice">{notice}</p>{/if}

<style>
  :global(html) { font-size: calc(100vw / 80); }
  :global(body) {
    margin: 0; overflow: hidden; background: #0d1017; color: #eef1f7;
    font-family: "Segoe UI Variable Display", "Segoe UI", sans-serif;
  }
  .notice {
    position: fixed; left: 50%; bottom: 1.5rem; transform: translateX(-50%); z-index: 4; margin: 0;
    background: rgba(20, 24, 36, 0.92); padding: 0.75rem 1.25rem; border-radius: 999px; font-size: 1rem;
  }
</style>
