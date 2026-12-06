import { tr } from "./i18n.svelte";

/** Mirrors the Rust msi::Profile serde shape. */
export type Profile = "default" | "auto" | "endurance" | { manual: number };

export const MANUAL_STEPS = [8, 12, 15, 17, 20, 25, 30];

export const PROFILE_OPTIONS: Profile[] = ["default", "auto", "endurance", ...MANUAL_STEPS.map((w) => ({ manual: w }))];

export function profileLabel(p: Profile): string {
  if (typeof p === "object") return `${p.manual} W`;
  return { default: "Standard", auto: tr("Automatisch", "Automatic"), endurance: tr("Akku sparen", "Save battery") }[p];
}

export function sameProfile(a: Profile, b: Profile): boolean {
  if (typeof a === "object" || typeof b === "object") {
    return typeof a === "object" && typeof b === "object" && a.manual === b.manual;
  }
  return a === b;
}
