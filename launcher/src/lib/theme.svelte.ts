import { imageUrl, ownBackground } from "./api";
import { tr } from "./i18n.svelte";

/** Colour themes; the colours are in app.css (html[data-theme]). */
export const THEMES = ["night", "black", "ocean", "forest", "berry", "ember"] as const;
export type Theme = (typeof THEMES)[number];
export const themeName = (t: Theme) => ({ night: tr("Nacht", "Night"), black: tr("Schwarz", "Black"), ocean: tr("Ozean", "Ocean"), forest: tr("Wald", "Forest"), berry: tr("Beere", "Berry"), ember: tr("Glut", "Ember") })[t];

/** own = the user's picture behind the library instead of the game's. */
export const look = $state<{ theme: Theme; own: boolean; background: string | null }>({ theme: "night", own: false, background: null });

export function setTheme(theme: Theme) {
  look.theme = theme;
  localStorage.setItem("theme", theme);
  document.documentElement.dataset.theme = theme;
}

/** Returns whether the picture was found. */
export async function setOwnBackground(on: boolean): Promise<boolean> {
  look.background = on ? imageUrl(await ownBackground().catch(() => null)) : null;
  look.own = !!look.background;
  localStorage.setItem("own-background", look.own ? "on" : "off");
  return look.own === on;
}

function load() {
  const saved = localStorage.getItem("theme") as Theme;
  setTheme(THEMES.includes(saved) ? saved : "night");
}

if (typeof window !== "undefined") {
  load();
  if (localStorage.getItem("own-background") === "on") setOwnBackground(true);
  window.addEventListener("storage", (e) => e.key === "theme" && load()); // the quick menu is a window of its own
}
