<script lang="ts">
  import { onMount, tick } from "svelte";
  import {
    checkEmulatorUpdates, getCollections, setCollections, steamDownloads, typicalMinutes, steamDialog, steamOwned, getAchievements, getArt, getFan, getFps, getLibrary, getMeta, imageUrl, installEmulator, launchEmulator, launchGame,
    listEmulators, onEmuProgress, onGameEvent, onPad, reportReady, rescan,
    getProfile, onPowerNotice, setProfile, getMarks, setMark, checkUpdate,
    type Achievement, type Collections, type Download, type Art, type Marks, type EmuProgress, type EmuStatus, type Game, type GameMeta, type PadEvent,
  } from "$lib/api";
  import Achievements from "$lib/Achievements.svelte";
  import Backdrop from "$lib/Backdrop.svelte";
  import CoverPicker from "$lib/CoverPicker.svelte";
  import Detail from "$lib/Detail.svelte";
  import Emulators from "$lib/Emulators.svelte";
  import Settings from "$lib/Settings.svelte";
  import Captures from "$lib/Captures.svelte";
  import { emuAction, emuUpdate } from "$lib/emu";
  import GameMenu from "$lib/GameMenu.svelte";
  import Home from "$lib/Home.svelte";
  import Start from "$lib/Start.svelte";
  import Stats from "$lib/Stats.svelte";
  import Welcome from "$lib/Welcome.svelte";
  import { look } from "$lib/theme.svelte";
  import { feel, lightFor } from "$lib/feel";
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
  let tab = $state<Tab>("start");
  let query = $state("");
  let focusId = $state<string | null>(null);
  let view = $state<"home" | "detail" | "search" | "profile" | "settings" | "achievements" | "cover" | "more" | "stats" | "welcome">("home");
  let profiles = $state<Record<string, Profile>>({});
  let fpsLimits = $state<Record<string, number>>({});
  let fanLevels = $state<Record<string, FanLevel>>({});
  let picker: ProfilePicker | undefined = $state();
  // The window hides right after a launch, so a profile warning is shown when the launcher returns.
  let launchWarning: string | null = null;
  let launching = $state(false);
  let coverRect = $state<DOMRect | null>(null);
  /** The game page stays under its own sheets and dialogs. */
  const onGamePage = $derived(view === "detail" || view === "profile" || view === "achievements" || view === "cover" || view === "more");
  /** Open game page: its own game, whatever the list behind it does. */
  let pinned = $state<Game | null>(null);
  let owned = $state<Game[]>([]);
  let collections = $state<Collections>({});
  let downloads = $state<Download[]>([]);
  let typical = $state<Record<string, number | null>>({});
  let welcome: Welcome | undefined = $state();
  let ownedLoaded = false;
  let start: Start | undefined = $state();
  let stats: Stats | undefined = $state();
  let more: GameMenu | undefined = $state();
  let art = $state<Record<string, Art>>({});
  let meta = $state<Record<string, GameMeta>>({});
  let notice = $state("");
  let keyboard: Keyboard | undefined = $state();
  let settings: Settings | undefined = $state();
  let captures: Captures | undefined = $state();
  let marks = $state<Marks>(NO_MARKS);
  let updateVersion = $state<string | null>(null);
  let achievements = $state<Record<string, Achievement[] | null>>({});
  let achievementList: Achievements | undefined = $state();
  let covers: CoverPicker | undefined = $state();
  /** Read again for every visit: a game may have unlocked something. */
  const loadAchievements = (id: string) => getAchievements(id).then((l) => (achievements[id] = l)).catch((err) => (notice = errText(err)));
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

  const recent = $derived(visibleGames(games, "recent", "", marks).slice(0, 8));
  const tabs = $derived.by<Tab[]>(() => {
    const base = tabsFor(games, marks);
    // Own collections stand before the stores.
    const at = base.findIndex((t) => !["all", "recent", "favorites"].includes(t));
    const own = Object.keys(collections).sort((a, b) => a.localeCompare(b)).filter((n) => games.some((g) => collections[n].includes(g.id))).map((n): Tab => `collection:${n}`);
    return [...(recent.length ? (["start"] as Tab[]) : []), ...base.slice(0, at), ...own, ...base.slice(at), ...(games.some((g) => g.source === "steam") ? (["install"] as Tab[]) : [])];
  });
  $effect(() => {
    if (currentTab !== "install" || ownedLoaded) return;
    ownedLoaded = true;
    steamOwned().then((l) => (owned = l)).catch((err) => {
      ownedLoaded = false;
      notice = errText(err);
    });
  });
  const isInstalled = (g: Game) => games.some((x) => x.id === g.id);
  const currentTab = $derived(tabs.includes(tab) ? tab : "all");
  const list = $derived(currentTab === "install" ? visibleGames(owned, "all", query) : currentTab.startsWith("collection:") ? visibleGames(games.filter((g) => collections[currentTab.slice(11)]?.includes(g.id)), "all", query, marks) : visibleGames(games, currentTab === "start" ? "recent" : currentTab, query, marks));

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
  const focused = $derived((pinned ?? list[focus]) as Game | undefined);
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
      // Hundreds of games: only the covers around the focus.
      if (currentTab === "install" && !pinned) loadAllArt(list.slice(Math.max(0, focus - 12), focus + 18).map((g) => g.id));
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

  // Messages go away by themselves instead of covering the button hints.
  $effect(() => {
    if (!notice) return;
    const t = setTimeout(() => (notice = ""), 8000);
    return () => clearTimeout(t);
  });

  // Stick light follows the game the focus rests on.
  $effect(() => {
    const url = focused && imageUrl(art[focused.id]?.hero ?? art[focused.id]?.cover ?? null);
    if (!url) return;
    const t = setTimeout(() => lightFor(url), 700);
    return () => clearTimeout(t);
  });

  function play(g: Game) {
    notice = "";
    if (launching) return;
    if (!isInstalled(g)) {
      notice = tr("Steam öffnet die Installation", "Steam opens the installation");
      steamDialog(g.id, false).catch((err) => (notice = errText(err)));
      return;
    }
    launching = true;
    feel("launch");
    launchGame(g.id)
      .then((warning) => (launchWarning = warning))
      .catch((err) => (notice = errText(err)))
      .finally(() => (launching = false));
  }

  function openGame(g: Game, rect: DOMRect | null) {
    pinned = g;
    focusId = g.id;
    arts.request(g.id);
    metas.request(g.id);
    loadAchievements(g.id);
    if (!(g.id in typical)) typicalMinutes(g.id).then((m) => (typical[g.id] = m)).catch(() => {});
    loadChoices(g);
    coverRect = rect;
    view = "detail";
  }

  function loadChoices(g: Game) {
    getProfile(g.id).then((p) => (profiles[g.id] = p)).catch(() => {});
    getFps(g.id).then((f) => (fpsLimits[g.id] = f)).catch(() => {});
    getFan(g.id).then((f) => (fanLevels[g.id] = f)).catch(() => {});
  }

  function closeGame() {
    pinned = null;
    view = "home";
  }

  /** New installs and removals show up when the launcher comes back to the front. */
  let scanned = Date.now();
  async function refresh(now = false) {
    if (!ready || (!now && Date.now() - scanned < 60_000)) return;
    scanned = Date.now();
    games = (await rescan()).games;
    owned = owned.filter((g) => !isInstalled(g));
  }

  async function pollDownloads() {
    if (document.hidden) return;
    const next = await steamDownloads().catch(() => downloads);
    const done = downloads.some((d) => !next.some((n) => n.id === d.id));
    downloads = next;
    if (done) refresh(true);
  }

  function onPadEvent(e: PadEvent) {
    feel(e);
    handle(e);
  }

  function handle(e: PadEvent) {
    if (view === "search") return keyboard?.handle(e);
    if (view === "profile") return picker?.handle(e);
    if (view === "settings") return settings?.handle(e);
    if (view === "achievements") return achievementList?.handle(e);
    if (view === "cover") return covers?.handle(e);
    if (view === "more") return more?.handle(e);
    if (view === "stats") return stats?.handle(e);
    if (view === "welcome") {
      welcome?.handle(e);
      return;
    }
    if (view === "detail") {
      if (!focused) closeGame();
      else if (e === "confirm") play(focused);
      else if (e === "details" && device.supported && isInstalled(focused)) view = "profile";
      else if (e === "search" && isInstalled(focused)) toggleMark(focused.id, "favorite");
      else if (e === "menu") view = "more";
      else if (e === "next_source" && achievements[focused.id]) view = "achievements";
      else if (e === "back") closeGame();
      return;
    }
    if (e === "prev_source" || e === "next_source") {
      tab = nextTab(tabs, currentTab, e === "prev_source" ? -1 : 1);
      return;
    }
    if (e === "menu") {
      notice = "";
      view = "settings";
      return;
    }
    if (currentTab === "start" && e !== "search") return start?.handle(e);
    if (currentTab === "captures") return captures?.handle(e);
    if (currentTab === "emulators") {
      if (e === "up" || e === "down" || e === "left" || e === "right") emuFocus = Math.max(0, moveFocus(emuFocus, e, emus.length, COLS));
      else if (e === "confirm") runEmu(emus[emuFocus]);
      else if (e === "details") runEmu(emus[emuFocus], true);
      return;
    }
    if (e === "up" || e === "down" || e === "left" || e === "right") setFocusIndex(moveFocus(focus, e, list.length, COLS));
    else if (e === "search") {
      if (currentTab === "start") tab = "all";
      view = "search";
    }
    else if (e === "confirm" && focused) openGame(focused, document.getElementById(`tile-${focus}`)?.getBoundingClientRect() ?? null);
    else if (e === "back" && query) query = "";
  }

  const KEYS: Record<string, PadEvent> = {
    ArrowLeft: "left", ArrowRight: "right", ArrowUp: "up", ArrowDown: "down",
    Enter: "confirm", Escape: "back", q: "prev_source", e: "next_source", "/": "search", Backspace: "details", m: "menu",
  };
  function onKey(ev: KeyboardEvent) {
    if (ev.target instanceof HTMLInputElement && ev.key !== "Enter" && ev.key !== "Escape") return; // typing
    const mapped = KEYS[ev.key];
    if (mapped) {
      ev.preventDefault();
      handle(mapped);
    }
  }

  onMount(() => {
    const unlisten = [
      onPad(onPadEvent),
      onPowerNotice((text) => (notice = errText(text))),
      onGameEvent("game-ended", (id) => {
        notice = errText(launchWarning ?? "");
        launchWarning = null;
        metas.forget(id);
        metas.request(id);
        loadAchievements(id);
        loadMarks();
      }),
      onGameEvent("launch-timeout", () => (notice = tr("Spiel startet nicht? View + Menü gedrückt halten bringt dich jederzeit zurück.", "Game not starting? Hold View + Menu to come back at any time."))),
      onEmuProgress((p) => {
        if (progress[p.id]) progress[p.id] = p;
      }),
    ];
    // With the marks, so the start page is there from the first picture on.
    Promise.all([getLibrary(), loadMarks()]).then(async ([cached]) => {
      games = cached;
      await tick();
      reportReady(Date.now());
      ready = true;
      // First start: nothing played yet and the setup was never shown.
      if (!localStorage.getItem("welcome") && !Object.keys(marks.last_played).length) view = "welcome";
      getCollections().then((c) => (collections = c)).catch(() => {});
      const report = await rescan();
      games = report.games;
      if (report.errors.length) notice = report.errors.map((e) => `${e.source}: ${errText(e.message)}`).join(" | ");
      loadMarks();
      checkUpdate()
        .then((v) => {
          updateVersion = v;
          if (v && !notice) notice = tr(`Update ${v} verfügbar: Menü-Taste öffnet die Einstellungen`, `Update ${v} available: the Menu button opens the settings`);
        })
        .catch(() => {});
      loadAllArt(visibleGames(games, "all", "").map((g) => g.id));
    });
    const poll = setInterval(pollDownloads, 5000);
    return () => {
      clearInterval(poll);
      unlisten.forEach((p) => p.then((f) => f()));
    };
  });
</script>

<svelte:window onkeydown={onKey} onfocus={() => refresh()} />

<Backdrop tall={currentTab === "start"} url={look.own && currentTab !== "start" ? look.background : currentTab !== "emulators" && currentTab !== "captures" && focused ? imageUrl(art[focused.id]?.hero ?? null) : null} />
{#if currentTab === "start"}
  <Home games={[]} focus={-1} {tabs} tab={currentTab} {query} {art} subtitle="" download={downloads[0]}>
    <Start
      bind:this={start}
      games={recent} {art} {meta} {achievements} {launching}
      onfocusgame={(g) => {
        focusId = g.id;
        if (!(g.id in achievements)) loadAchievements(g.id);
      }}
      onplay={play}
      onopen={(g) => openGame(g, null)}
      onrandom={() => {
        const fresh = games.filter((g) => !marks.hidden.includes(g.id) && !marks.last_played[g.id]);
        const pool = fresh.length ? fresh : games;
        if (pool.length) openGame(pool[Math.floor(Math.random() * pool.length)], null);
      }}
      onstats={() => (view = "stats")}
    />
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
  <Home games={list} {focus} {tabs} tab={currentTab} {query} {art} {subtitle} {favorites} download={downloads[0]} />
{/if}
{#if view === "settings"}
  <div class="sheet"><Settings bind:this={settings} available={updateVersion} onclose={() => (view = "home")} onsetup={() => (view = "welcome")} /></div>
{/if}
{#if view === "achievements" && focused && achievements[focused.id]}
  <Achievements bind:this={achievementList} title={focused.title} list={achievements[focused.id]!} onclose={() => (view = "detail")} />
{/if}
{#if view === "welcome"}
  <Welcome
    bind:this={welcome}
    onclose={() => {
      localStorage.setItem("welcome", "done");
      view = "home";
    }}
  />
{/if}
{#if view === "stats"}
  <Stats bind:this={stats} {games} {art} onclose={() => (view = "home")} />
{/if}
{#if view === "more" && focused}
  {@const game = focused}
  <GameMenu
    bind:this={more}
    {game}
    installed={isInstalled(game)}
    hidden={marks.hidden.includes(game.id)}
    oncover={() => (view = "cover")}
    onhide={() => {
      pinned = null;
      toggleMark(game.id, "hidden");
    }}
    {collections}
    oncollections={(all) => {
      collections = all;
      setCollections(all).catch((err) => (notice = errText(err)));
    }}
    onapplied={() => loadChoices(game)}
    onnotice={(text) => (notice = text)}
    onclose={() => (view = "detail")}
  />
{/if}
{#if view === "cover" && focused}
  {@const gameId = focused.id}
  <CoverPicker bind:this={covers} id={gameId} title={focused.title} onpick={(a) => (art[gameId] = a)} onclose={() => (view = "detail")} />
{/if}
{#if onGamePage && focused}
  <Detail from={coverRect} starting={launching} achievements={achievements[focused.id] ?? null} game={focused} art={art[focused.id]} meta={meta[focused.id] ?? null} profile={profiles[focused.id] ?? "default"} fps={fpsLimits[focused.id] ?? 0} fan={fanLevels[focused.id] ?? "standard"} favorite={favorites.has(focused.id)} installed={isInstalled(focused)} covered={view !== "detail"} typical={typical[focused.id] ?? null} />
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
  .notice {
    position: fixed; left: 50%; bottom: 1.5rem; transform: translateX(-50%); z-index: 4; margin: 0; max-width: 60rem; box-sizing: border-box;
    background: var(--panel); border: 1px solid var(--line); padding: 0.75rem 1.5rem; border-radius: 1.5rem; font-size: 1.0625rem; text-align: center;
    box-shadow: 0 1rem 2.5rem rgba(0, 0, 0, 0.5);
  }
</style>
