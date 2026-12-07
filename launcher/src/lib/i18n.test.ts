import { afterEach, describe, expect, it } from "vitest";
import { emuAction } from "./emu";
import { formatLastPlayed, formatPlaytime, formatSize } from "./format";
import { errText, i18n } from "./i18n.svelte";
import { tabLabel } from "./nav";

afterEach(() => (i18n.lang = "de"));

describe("english", () => {
  it("translates labels and formats", () => {
    i18n.lang = "en";
    expect(tabLabel("captures")).toBe("Captures");
    expect(formatPlaytime(725)).toBe("12 h");
    expect(formatLastPlayed(0, 3 * 86400)).toBe("3 days ago");
    expect(formatSize(1_073_741_824)).toBe("1.0 GB");
    expect(emuAction({ id: "x", name: "x", system: "x", installed: null, latest: null, has_asset: true }, false).label).toBe("Install");
  });

  it("translates nested backend errors, longest match first", () => {
    const e = "Leistung nicht angewendet: MSI-Dienst nicht erreichbar: (os error 231)";
    expect(errText(e)).toBe(e);
    i18n.lang = "en";
    expect(errText(e)).toBe("Power not applied: MSI service not reachable: (os error 231)");
    expect(errText("Update-Prüfung nicht möglich")).toBe("Update check not possible");
  });
});
