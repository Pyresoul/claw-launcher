import { locale, tr } from "./i18n.svelte";

const DAY = 86400;

export function formatPlaytime(minutes: number | null): string | null {
  if (minutes == null) return null;
  return minutes < 60 ? `${minutes} ${tr("Min.", "min")}` : `${Math.floor(minutes / 60)} ${tr("Std.", "h")}`;
}

/** unix and now in seconds. */
export function formatLastPlayed(unix: number | null, now: number): string | null {
  if (unix == null) return null;
  const days = Math.floor((now - unix) / DAY);
  if (days <= 0) return tr("heute", "today");
  if (days === 1) return tr("gestern", "yesterday");
  if (days < 30) return tr(`vor ${days} Tagen`, `${days} days ago`);
  const d = new Date(unix * 1000);
  const two = (n: number) => String(n).padStart(2, "0");
  return tr(`am ${two(d.getDate())}.${two(d.getMonth() + 1)}.${d.getFullYear()}`, `on ${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}`);
}

export function formatSize(bytes: number | null): string | null {
  if (bytes == null) return null;
  const gb = bytes / 1024 ** 3;
  if (gb >= 1) return `${gb.toLocaleString(locale(), { minimumFractionDigits: 1, maximumFractionDigits: 1 })} GB`;
  return `${Math.round(bytes / 1024 ** 2)} MB`;
}

/** Deterministic dark gradient for games without a cover. */
export function generatedCover(title: string): { from: string; to: string } {
  // FNV-1a: spreads similar titles over the colour wheel better than a plain *31 hash.
  let h = 2166136261;
  for (const c of title) h = Math.imul(h ^ c.codePointAt(0)!, 16777619) >>> 0;
  const hue = h % 360;
  return { from: `hsl(${hue} 45% 24%)`, to: `hsl(${(hue + 30) % 360} 50% 9%)` };
}
