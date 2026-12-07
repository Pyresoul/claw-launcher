import { setLight } from "./api";
import { errText } from "./i18n.svelte";

/** On/off choices that only concern the interface (localStorage). */
export type Pref = "trailer" | "sound" | "rumble" | "light";
const DEFAULTS: Record<Pref, boolean> = { trailer: true, sound: true, rumble: true, light: false };

export const prefs = $state<Record<Pref, boolean>>({ ...DEFAULTS });
if (typeof window !== "undefined") {
  for (const key of Object.keys(DEFAULTS) as Pref[]) {
    const saved = localStorage.getItem(`pref-${key}`);
    if (saved) prefs[key] = saved === "on";
  }
}

/** Returns an error text, or "". */
export async function setPref(key: Pref, on: boolean): Promise<string> {
  prefs[key] = on;
  localStorage.setItem(`pref-${key}`, on ? "on" : "off");
  if (key !== "light") return "";
  try {
    await setLight(on ? [90, 130, 255] : null);
    return "";
  } catch (err) {
    if (on) {
      prefs.light = false;
      localStorage.setItem("pref-light", "off");
    }
    return errText(err);
  }
}
