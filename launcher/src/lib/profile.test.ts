import { describe, expect, it } from "vitest";
import { PROFILE_OPTIONS, profileLabel, sameProfile } from "./profile";

describe("profile", () => {
  it("labels", () => {
    expect(profileLabel("default")).toBe("Standard");
    expect(profileLabel("auto")).toBe("Automatisch");
    expect(profileLabel("endurance")).toBe("Akku sparen");
    expect(profileLabel({ manual: 17 })).toBe("17 W");
  });

  it("options: default, auto, endurance, then 8..30 W", () => {
    expect(PROFILE_OPTIONS.map(profileLabel)).toEqual([
      "Standard", "Automatisch", "Akku sparen", "8 W", "12 W", "15 W", "17 W", "20 W", "25 W", "30 W",
    ]);
  });

  it("sameProfile compares manual watts", () => {
    expect(sameProfile({ manual: 17 }, { manual: 17 })).toBe(true);
    expect(sameProfile({ manual: 17 }, { manual: 20 })).toBe(false);
    expect(sameProfile("auto", "auto")).toBe(true);
    expect(sameProfile("auto", { manual: 8 })).toBe(false);
  });
});
