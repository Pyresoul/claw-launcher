import { describe, expect, it } from "vitest";
import type { EmuStatus } from "./api";
import { emuAction, emuUpdate, formatProgress } from "./emu";

const s = (over: Partial<EmuStatus>): EmuStatus => ({
  id: "cemu", name: "Cemu", system: "Wii U", installed: null, latest: "v2.6", has_asset: true, ...over,
});

describe("emuAction (A)", () => {
  it("not installed -> install", () => {
    expect(emuAction(s({}), false)).toEqual({ kind: "install", label: "Installieren" });
  });
  it("installed and current -> launch", () => {
    expect(emuAction(s({ installed: "v2.6" }), false)).toEqual({ kind: "launch", label: "Starten" });
  });
  it("installed with newer version -> still launch (update is on X)", () => {
    expect(emuAction(s({ installed: "v2.5" }), false)).toEqual({ kind: "launch", label: "Starten" });
  });
  it("busy wins", () => {
    expect(emuAction(s({ installed: "v2.5" }), true)).toEqual({ kind: "busy", label: "Wird geladen …" });
  });
  it("no windows asset and not installed -> unavailable", () => {
    expect(emuAction(s({ has_asset: false }), false)).toEqual({ kind: "unavailable", label: "Kein Windows-Download" });
  });
  it("installed but latest unknown (offline) -> launch", () => {
    expect(emuAction(s({ installed: "v2.6", latest: null }), false).kind).toBe("launch");
  });
});

describe("emuUpdate (X)", () => {
  it("newer version with asset -> hint", () => {
    expect(emuUpdate(s({ installed: "v2.5" }))).toBe("X: Aktualisieren auf v2.6");
  });
  it("long build tags are not shown", () => {
    expect(emuUpdate(s({ installed: "build-aaa", latest: "build-ee50b804ac62483b" }))).toBe("X: Aktualisieren (neue Version)");
  });
  it("newer release without windows asset -> no update", () => {
    expect(emuUpdate(s({ installed: "v2.5", has_asset: false }))).toBeNull();
  });
  it("current or not installed -> no update", () => {
    expect(emuUpdate(s({ installed: "v2.6" }))).toBeNull();
    expect(emuUpdate(s({}))).toBeNull();
  });
});

describe("formatProgress", () => {
  it("formats MB", () => {
    expect(formatProgress(5 * 1024 * 1024, 20 * 1024 * 1024)).toBe("5 / 20 MB");
    expect(formatProgress(5 * 1024 * 1024, 0)).toBe("5 MB");
  });
});
