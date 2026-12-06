import { describe, expect, it } from "vitest";
import { formatLastPlayed, formatPlaytime, formatSize, generatedCover } from "./format";

const DAY = 86400;

describe("format", () => {
  it("formatPlaytime", () => {
    expect(formatPlaytime(33)).toBe("33 Min.");
    expect(formatPlaytime(725)).toBe("12 Std.");
    expect(formatPlaytime(null)).toBeNull();
  });

  it("formatLastPlayed", () => {
    const now = 1_800_000_000;
    expect(formatLastPlayed(now - 3600, now)).toBe("heute");
    expect(formatLastPlayed(now - DAY - 10, now)).toBe("gestern");
    expect(formatLastPlayed(now - 3 * DAY, now)).toBe("vor 3 Tagen");
    expect(formatLastPlayed(now - 40 * DAY, now)).toMatch(/^am \d{2}\.\d{2}\.\d{4}$/);
    expect(formatLastPlayed(null, now)).toBeNull();
  });

  it("formatSize", () => {
    expect(formatSize(1_073_741_824)).toBe("1,0 GB");
    expect(formatSize(691_846_347)).toBe("660 MB");
    expect(formatSize(null)).toBeNull();
  });

  it("generatedCover_is_stable", () => {
    expect(generatedCover("TUNIC")).toEqual(generatedCover("TUNIC"));
    expect(generatedCover("TUNIC")).not.toEqual(generatedCover("Brotato"));
  });
});
