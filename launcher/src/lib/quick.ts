import type { PadEvent } from "./api";
import { tr } from "./i18n.svelte";

export type QuickAction = "apply" | "library" | "close" | "dec" | "inc" | null;

const ACTIONS: Partial<Record<PadEvent, QuickAction>> = { confirm: "apply", search: "library", back: "close" };

/** Quick menu navigation over tile rows (flat indices): d-pad moves, A apply, Y library, B back to the game.
 *  Up/down land on the tile at the same horizontal position in the neighbouring row.
 *  A row with a single tile is a slider: left/right give "dec"/"inc". */
export function quickStep(focus: number, e: PadEvent, rows: number[]): { focus: number; action: QuickAction } {
  let r = 0;
  let start = 0;
  while (r < rows.length - 1 && focus >= start + rows[r]) start += rows[r++];
  const col = focus - start;
  if ((e === "left" || e === "right") && rows[r] === 1) return { focus, action: e === "left" ? "dec" : "inc" };
  if (e === "left") return { focus: start + Math.max(0, col - 1), action: null };
  if (e === "right") return { focus: start + Math.min(rows[r] - 1, col + 1), action: null };
  if (e === "up" || e === "down") {
    const t = e === "up" ? r - 1 : r + 1;
    if (t < 0 || t >= rows.length) return { focus, action: null };
    const tStart = rows.slice(0, t).reduce((a, b) => a + b, 0);
    const tCol = Math.min(rows[t] - 1, Math.floor(((col + 0.5) / rows[r]) * rows[t]));
    return { focus: tStart + tCol, action: null };
  }
  return { focus, action: ACTIONS[e] ?? null };
}

/** FPS limits in the quick menu (Intel driver frame limit); 0 = no limit. Mirrors fps::STEPS in Rust. */
export const FPS_OPTIONS = [0, 30, 40, 45, 60];

export function fpsLabel(fps: number): string {
  return fps === 0 ? tr("Aus", "Off") : `${fps} FPS`;
}

/** Fan levels (EC fan curve derived from MSI's own); mirrors fan::Level in Rust. */
export type FanLevel = "standard" | "quiet" | "cool";
export const FAN_OPTIONS: FanLevel[] = ["standard", "quiet", "cool"];

export function fanLabel(level: FanLevel): string {
  return { standard: "Standard", quiet: tr("Leise", "Quiet"), cool: tr("Kühl", "Cool") }[level];
}
