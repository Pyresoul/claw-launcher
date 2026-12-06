import type { EmuStatus } from "./api";
import { tr } from "./i18n.svelte";

export type EmuActionKind = "install" | "launch" | "busy" | "unavailable";

/** What A does on an emulator tile. An installed emulator always starts, even when an update exists
 *  (offline or a release without Windows build must never block it); updates are on X. */
export function emuAction(s: EmuStatus, busy: boolean): { kind: EmuActionKind; label: string } {
  if (busy) return { kind: "busy", label: tr("Wird geladen …", "Loading …") };
  if (s.installed) return { kind: "launch", label: tr("Starten", "Start") };
  if (!s.has_asset) return { kind: "unavailable", label: tr("Kein Windows-Download", "No Windows download") };
  return { kind: "install", label: tr("Installieren", "Install") };
}

/** Hint for X when a newer installable version exists, else null. */
export function emuUpdate(s: EmuStatus): string | null {
  if (!s.installed || !s.latest || s.latest === s.installed || !s.has_asset) return null;
  // Nightly-style tags (e.g. RPCS3 "build-<sha>") are noise on a tile.
  return s.latest.length > 12 ? tr("X: Aktualisieren (neue Version)", "X: Update (new version)") : tr(`X: Aktualisieren auf ${s.latest}`, `X: Update to ${s.latest}`);
}

export function formatProgress(done: number, total: number): string {
  const mb = (n: number) => Math.round(n / 1024 ** 2);
  return total > 0 ? `${mb(done)} / ${mb(total)} MB` : `${mb(done)} MB`;
}
