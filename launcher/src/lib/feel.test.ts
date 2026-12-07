import { describe, expect, it } from "vitest";
import { presetText, shareUrl, toggleIn } from "./collections";
import { vivid } from "./color";
import { lastWeek, thisYear } from "./stats";

describe("vivid", () => {
  it("picks the strongest colour at full saturation", () => {
    const px = [...Array(6).fill([60, 60, 62, 255]), [200, 40, 30, 255], [190, 45, 30, 255], [40, 60, 90, 255]].flat();
    const [r, g, b] = vivid(px);
    expect(r).toBe(255);
    expect(b).toBe(0);
    expect(g).toBeLessThan(30);
    expect(vivid([80, 80, 80, 255])).toEqual([150, 150, 150]);
  });
});

describe("statistics", () => {
  const at = (d: string) => new Date(d).getTime();
  const s = (d: string, minutes: number) => ({ id: "x", end: at(d) / 1000, minutes });
  it("sums per day and year", () => {
    const now = at("2026-12-07T20:00");
    const all = [s("2025-12-31T23:00", 99), s("2026-11-30T23:59", 7), s("2026-12-01T00:10", 10), s("2026-12-07T01:00", 20), s("2026-12-07T19:00", 30)];
    expect(lastWeek(all, now).map((d) => d.minutes)).toEqual([10, 0, 0, 0, 0, 0, 50]);
    expect(thisYear(all, now)).toBe(67);
  });
});

describe("collections", () => {
  it("adds, removes and drops empty ones", () => {
    const one = toggleIn({}, "Couch", "a");
    expect(one).toEqual({ Couch: ["a"] });
    expect(toggleIn(one, "Couch", "b")).toEqual({ Couch: ["a", "b"] });
    expect(toggleIn(one, "Couch", "a")).toEqual({});
  });
  it("shares only the game and its settings", () => {
    const p = { watts: 12, fps: 60, hz: 0 };
    expect(presetText(p)).toBe("12 W, 60 FPS");
    const url = decodeURIComponent(shareUrl({ id: "steam:1", title: "A & B", source: "steam", launch: { kind: "url", url: "x" }, install_dir: "C:\\Users\\me", size_bytes: 1, platform: null }, p));
    expect(url).toContain('"steam:1": {"watts":12,"fps":60,"hz":0}');
    expect(url).not.toContain("Users");
  });
});
