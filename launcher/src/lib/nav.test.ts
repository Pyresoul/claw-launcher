import { describe, expect, it } from "vitest";
import type { Game } from "./api";
import { RECENT_MAX, moveFocus, nextTab, refocus, tabLabel, tabsFor, visibleGames } from "./nav";

const g = (id: string, title: string, source: Game["source"] = "steam", platform: string | null = null): Game => ({
  id,
  title,
  source,
  launch: { kind: "url", url: "x://" },
  install_dir: null,
  size_bytes: null,
  platform,
});

describe("nav", () => {
  it("tabsFor_one_tab_per_console_in_console_order", () => {
    const list = [g("1", "A", "emulator", "PlayStation 2"), g("2", "B", "steam"), g("3", "C", "emulator", "Nintendo Switch"), g("4", "D", "emulator", "PlayStation 2")];
    expect(tabsFor(list)).toEqual(["all", "steam", "platform:Nintendo Switch", "platform:PlayStation 2", "captures", "emulators", "settings"]);
  });

  it("console_tabs_filter_and_label", () => {
    const list = [g("1", "A", "emulator", "PlayStation 2"), g("3", "C", "emulator", "Nintendo Switch")];
    expect(visibleGames(list, "platform:Nintendo Switch", "").map((x) => x.id)).toEqual(["3"]);
    expect(tabLabel("platform:Nintendo Switch")).toBe("Switch");
    expect(tabLabel("platform:PlayStation 2")).toBe("PS2");
    expect(tabLabel("platform:Neo Geo")).toBe("Neo Geo");
    expect(tabLabel("all")).toBe("Alle");
  });

  it("tabsFor_only_present_sources", () => {
    expect(tabsFor([g("1", "A", "ubisoft"), g("2", "B", "steam")])).toEqual(["all", "steam", "ubisoft", "captures", "emulators", "settings"]);
    expect(tabsFor([])).toEqual(["all", "captures", "emulators", "settings"]);
  });

  it("mark_tabs_appear_only_when_they_have_games", () => {
    const list = [g("1", "A"), g("2", "B")];
    expect(tabsFor(list, { favorites: ["2"], hidden: ["1"], last_played: { "2": 5 } })).toEqual(["all", "recent", "favorites", "steam", "hidden", "captures", "emulators", "settings"]);
    expect(tabsFor(list, { favorites: ["9"], hidden: [], last_played: {} })).toEqual(["all", "steam", "captures", "emulators", "settings"]);
    expect([tabLabel("recent"), tabLabel("favorites"), tabLabel("hidden")]).toEqual(["Zuletzt", "Favoriten", "Ausgeblendet"]);
  });

  it("hidden_games_only_in_the_hidden_tab", () => {
    const list = [g("1", "A"), g("2", "B")];
    const marks = { favorites: ["1"], hidden: ["1"], last_played: { "1": 9 } };
    expect(visibleGames(list, "all", "", marks).map((x) => x.id)).toEqual(["2"]);
    expect(visibleGames(list, "favorites", "", marks)).toEqual([]);
    expect(visibleGames(list, "recent", "", marks)).toEqual([]);
    expect(visibleGames(list, "hidden", "", marks).map((x) => x.id)).toEqual(["1"]);
  });

  it("recent_newest_first_and_limited", () => {
    const list = Array.from({ length: 20 }, (_, i) => g(String(i), `T${i}`));
    const last_played = Object.fromEntries(list.map((x, i) => [x.id, 100 + i]));
    const recent = visibleGames(list, "recent", "", { favorites: [], hidden: [], last_played });
    expect(recent.length).toBe(RECENT_MAX);
    expect(recent[0].id).toBe("19");
    expect(visibleGames(list, "recent", "", { favorites: [], hidden: [], last_played: { "3": 0 } })).toEqual([]);
  });

  it("favorites_alphabetical", () => {
    const list = [g("1", "Zelda"), g("2", "Asterix"), g("3", "Mario")];
    expect(visibleGames(list, "favorites", "", { favorites: ["1", "2"], hidden: [], last_played: {} }).map((x) => x.title)).toEqual(["Asterix", "Zelda"]);
  });

  it("visibleGames_sorts_alphabetically", () => {
    const list = [g("1", "Zelda"), g("2", "Ägypten"), g("3", "apfel")];
    expect(visibleGames(list, "all", "").map((x) => x.title)).toEqual(["Ägypten", "apfel", "Zelda"]);
  });

  it("visibleGames_filters_tab_and_query", () => {
    const list = [g("1", "Stardew Valley"), g("2", "The Crew Motorfest", "ubisoft"), g("3", "Death Must Die")];
    expect(visibleGames(list, "ubisoft", "").map((x) => x.id)).toEqual(["2"]);
    expect(visibleGames(list, "all", "DEW").map((x) => x.id)).toEqual(["1"]);
  });

  it("filterGames_no_match", () => {
    expect(visibleGames([g("1", "TUNIC")], "all", "xyz")).toEqual([]);
  });

  it("moveFocus_grid", () => {
    expect(moveFocus(7, "up", 12, 6)).toBe(1);
    expect(moveFocus(1, "up", 12, 6)).toBe(1);
    expect(moveFocus(4, "down", 8, 6)).toBe(7);
    expect(moveFocus(7, "down", 8, 6)).toBe(7);
    expect(moveFocus(0, "left", 8, 6)).toBe(0);
    expect(moveFocus(7, "right", 8, 6)).toBe(7);
    expect(moveFocus(5, "right", 8, 6)).toBe(6);
  });

  it("moveFocus_empty_grid", () => {
    expect(moveFocus(0, "down", 0, 6)).toBe(-1);
  });

  it("refocus_keeps_game_by_id", () => {
    const list = [g("a", "A"), g("b", "B"), g("c", "C")];
    expect(refocus("c", list)).toBe(2);
    expect(refocus("gone", list)).toBe(0);
    expect(refocus(null, list)).toBe(0);
    expect(refocus("a", [])).toBe(-1);
  });

  it("nextTab_clamps", () => {
    const tabs = ["all", "steam", "ubisoft"] as const;
    expect(nextTab([...tabs], "all", 1)).toBe("steam");
    expect(nextTab([...tabs], "ubisoft", 1)).toBe("ubisoft");
    expect(nextTab([...tabs], "all", -1)).toBe("all");
  });
});
