import { describe, expect, it } from "vitest";
import { FAN_OPTIONS, FPS_OPTIONS, fanLabel, fpsLabel, quickStep } from "./quick";

describe("quickStep", () => {
  // Tile rows: 3 modes, 4 + 3 watt steps, 5 FPS limits, 3 fan levels (flat indices 0..17).
  const rows = [3, 4, 3, 5, 3];

  it("left/right on a single-tile row adjust its value", () => {
    expect(quickStep(0, "left", [1, 1, 3])).toEqual({ focus: 0, action: "dec" });
    expect(quickStep(1, "right", [1, 1, 3])).toEqual({ focus: 1, action: "inc" });
    expect(quickStep(3, "left", [1, 1, 3])).toEqual({ focus: 2, action: null });
    expect(quickStep(0, "down", [1, 1, 3]).focus).toBe(1);
    expect(quickStep(1, "down", [1, 1, 3]).focus).toBe(3);
  });

  it("left/right stay within the row", () => {
    expect(quickStep(0, "right", rows)).toEqual({ focus: 1, action: null });
    expect(quickStep(2, "right", rows)).toEqual({ focus: 2, action: null });
    expect(quickStep(3, "left", rows)).toEqual({ focus: 3, action: null });
    expect(quickStep(4, "left", rows)).toEqual({ focus: 3, action: null });
  });

  it("up/down keep the horizontal position", () => {
    expect(quickStep(0, "down", rows).focus).toBe(3); // left mode -> first watt
    expect(quickStep(2, "down", rows).focus).toBe(6); // right mode -> last of 4
    expect(quickStep(6, "down", rows).focus).toBe(9); // last of 4 -> last of 3
    expect(quickStep(8, "down", rows).focus).toBe(12); // middle of 3 -> middle of 5
    expect(quickStep(14, "down", rows).focus).toBe(17); // last FPS -> last fan
    expect(quickStep(17, "down", rows).focus).toBe(17);
    expect(quickStep(1, "up", rows).focus).toBe(1);
    expect(quickStep(12, "up", rows).focus).toBe(8);
  });

  it("A applies, Y opens the library, B closes", () => {
    expect(quickStep(3, "confirm", rows)).toEqual({ focus: 3, action: "apply" });
    expect(quickStep(3, "search", rows)).toEqual({ focus: 3, action: "library" });
    expect(quickStep(3, "back", rows)).toEqual({ focus: 3, action: "close" });
  });

  it("ignores other buttons", () => {
    expect(quickStep(2, "details", rows)).toEqual({ focus: 2, action: null });
  });
});

describe("fps", () => {
  it("offers Aus and four limits", () => {
    expect(FPS_OPTIONS.map(fpsLabel)).toEqual(["Aus", "30 FPS", "40 FPS", "45 FPS", "60 FPS"]);
  });
});

describe("fan", () => {
  it("offers Standard, Leise, Kühl", () => {
    expect(FAN_OPTIONS.map(fanLabel)).toEqual(["Standard", "Leise", "Kühl"]);
  });
});
