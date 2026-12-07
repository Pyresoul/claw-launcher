import { invoke } from "@tauri-apps/api/core";

/** Animations on or off: the choice from the settings, else the Windows setting. "Best performance" in Windows
 *  switches animations off for speed, not because someone is bothered by them, so it does not count. */
const KEY = "motion";
export const motion = $state({ on: true });

function apply(on: boolean) {
  motion.on = on;
  document.documentElement.classList.toggle("still", !on);
}

function load() {
  const saved = localStorage.getItem(KEY);
  if (saved) return apply(saved === "on");
  const reduced = matchMedia("(prefers-reduced-motion: reduce)").matches;
  apply(!reduced);
  if (reduced) invoke<boolean>("performance_preset").then((preset) => preset && apply(true)).catch(() => {});
}

export function setMotion(on: boolean) {
  localStorage.setItem(KEY, on ? "on" : "off");
  apply(on);
}

if (typeof window !== "undefined") {
  load();
  window.addEventListener("storage", (e) => e.key === KEY && load()); // the quick menu is a window of its own
}
