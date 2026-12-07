import type { Game, Marks } from "./api";
import { tr } from "./i18n.svelte";

/** Store tabs, one tab per console ("platform:<name>" from Game.platform) and the emulator manager. */
export type Tab = "start" | "install" | "all" | "recent" | "favorites" | "hidden" | "steam" | "ubisoft" | "epic" | "gog" | "ea" | "battlenet" | "manual" | "captures" | "emulators" | `platform:${string}` | `collection:${string}`;
export type Dir = "up" | "down" | "left" | "right";

const SOURCE_ORDER: Tab[] = ["steam", "epic", "gog", "ea", "battlenet", "ubisoft", "manual"];

/** Consoles in tab order with their short tab label (Game.platform names from roms.rs). */
const CONSOLES: [string, string][] = [
  ["Nintendo Switch", "Switch"], ["Nintendo 3DS", "3DS"], ["Nintendo DS", "DS"], ["Game Boy Advance", "GBA"],
  ["Game Boy", "Game Boy"], ["PlayStation 2", "PS2"], ["PlayStation", "PS1"], ["PSP", "PSP"],
  ["Xbox", "Xbox"], ["Dreamcast", "Dreamcast"],
];
const STORES: Record<string, string> = { steam: "Steam", epic: "Epic", gog: "GOG", ea: "EA", battlenet: "Battle.net", ubisoft: "Ubisoft" };
const LABELS: Record<string, [string, string]> = {
  start: ["Start", "Home"], install: ["Nicht installiert", "Not installed"], all: ["Alle", "All"], recent: ["Zuletzt", "Recent"], favorites: ["Favoriten", "Favorites"], hidden: ["Ausgeblendet", "Hidden"],
  manual: ["Eigene", "Own"], captures: ["Aufnahmen", "Captures"], emulators: ["Emulatoren", "Emulators"],
};

/** Store of a single game, for the library line and the game page. */
export const storeName = (s: Game["source"]) => STORES[s] ?? (s === "manual" ? tr("Eigenes Spiel", "Own game") : "Retro");

export function tabLabel(tab: Tab): string {
  if (tab.startsWith("collection:")) return tab.slice("collection:".length);
  if (tab.startsWith("platform:")) {
    const name = tab.slice("platform:".length);
    return CONSOLES.find(([n]) => n === name)?.[1] ?? name;
  }
  return LABELS[tab] ? tr(...LABELS[tab]) : (STORES[tab] ?? tab);
}

/** At most this many games in "Zuletzt" (three rows of the grid). */
export const RECENT_MAX = 18;

export const NO_MARKS: Marks = { favorites: [], hidden: [], last_played: {} };

/** "all", "Zuletzt"/"Favoriten" when they have games, every store that has games, one tab per console with games,
 *  "Ausgeblendet" when games are hidden, and always "captures" and "emulators" last. */
export function tabsFor(games: Game[], marks: Marks = NO_MARKS): Tab[] {
  const has = (tab: Tab) => visibleGames(games, tab, "", marks).length > 0;
  const markTabs = (["recent", "favorites"] as Tab[]).filter(has);
  const present = new Set(games.map((g) => g.source));
  const rank = (p: string) => { const i = CONSOLES.findIndex(([n]) => n === p); return i < 0 ? CONSOLES.length : i; };
  const platforms = [...new Set(games.filter((g) => g.source === "emulator" && g.platform).map((g) => g.platform!))]
    .sort((a, b) => rank(a) - rank(b) || a.localeCompare(b, "de"));
  return ["all", ...markTabs, ...SOURCE_ORDER.filter((s) => present.has(s as Game["source"])), ...platforms.map((p): Tab => `platform:${p}`), ...(has("hidden") ? (["hidden"] as Tab[]) : []), "captures", "emulators"];
}

/** Games of a tab, alphabetical (German collation), filtered by a case-insensitive title search.
 *  Hidden games appear only in "hidden"; "recent" is newest first and capped at RECENT_MAX. */
export function visibleGames(games: Game[], tab: Tab, query: string, marks: Marks = NO_MARKS): Game[] {
  const q = query.trim().toLocaleLowerCase("de");
  const hidden = new Set(marks.hidden);
  const favorites = new Set(marks.favorites);
  const last = (g: Game) => marks.last_played[g.id] ?? 0;
  const inTab = (g: Game) =>
    tab === "hidden" ? hidden.has(g.id)
    : hidden.has(g.id) ? false
    : tab === "recent" ? last(g) > 0
    : tab === "favorites" ? favorites.has(g.id)
    : tab === "all" || g.source === tab || (tab.startsWith("platform:") && g.platform === tab.slice(9));
  const list = games
    .filter((g) => inTab(g) && (!q || g.title.toLocaleLowerCase("de").includes(q)))
    .sort((a, b) => a.title.localeCompare(b.title, "de", { sensitivity: "base" }));
  return tab === "recent" ? list.sort((a, b) => last(b) - last(a)).slice(0, RECENT_MAX) : list;
}

/** Grid focus movement; clamps at the edges, "down" into a shorter last row lands on its last item. */
export function moveFocus(index: number, dir: Dir, count: number, cols: number): number {
  if (count <= 0) return -1;
  const i = Math.min(Math.max(index, 0), count - 1);
  switch (dir) {
    case "left":
      return Math.max(0, i - 1);
    case "right":
      return Math.min(count - 1, i + 1);
    case "up":
      return i - cols >= 0 ? i - cols : i;
    case "down":
      if (i + cols < count) return i + cols;
      return Math.floor(i / cols) < Math.floor((count - 1) / cols) ? count - 1 : i;
  }
}

/** Keep focus on the same game after the list changed; otherwise the first one. */
export function refocus(prevId: string | null, list: Game[]): number {
  if (!list.length) return -1;
  const i = prevId ? list.findIndex((g) => g.id === prevId) : -1;
  return i >= 0 ? i : 0;
}

export function nextTab(tabs: Tab[], current: Tab, dir: -1 | 1): Tab {
  const i = tabs.indexOf(current);
  return tabs[Math.min(tabs.length - 1, Math.max(0, i + dir))] ?? tabs[0];
}
