import type { Collections, Game, Preset } from "./api";
import { tr } from "./i18n.svelte";

/** Adds the game to a collection or takes it out; an empty collection disappears. */
export function toggleIn(all: Collections, name: string, id: string): Collections {
  const ids = all[name] ?? [];
  const next = ids.includes(id) ? ids.filter((x) => x !== id) : [...ids, id];
  const { [name]: _, ...rest } = all;
  return next.length ? { ...rest, [name]: next } : rest;
}

/** Existing collections, then ideas for new ones. */
export function suggested(all: Collections): string[] {
  const ideas = [tr("Couch", "Couch"), tr("Unterwegs", "On the go"), tr("Durchgespielt", "Finished")];
  return [...new Set([...Object.keys(all).sort((a, b) => a.localeCompare(b)), ...ideas])];
}

export const presetText = (p: Preset) => [p.watts && `${p.watts} W`, p.fps && `${p.fps} FPS`, p.hz && `${p.hz} Hz`].filter(Boolean).join(", ");

/** Prefilled GitHub issue: the user reads and sends it in the browser. */
export function shareUrl(game: Game, p: Preset): string {
  const line = `"${game.id}": ${JSON.stringify(p)}`;
  const body = `Game: ${game.title}\nSettings: ${presetText(p)}\n\n\`\`\`json\n${line}\n\`\`\`\n`;
  return `https://github.com/Pyresoul/claw-launcher/issues/new?title=${encodeURIComponent(`Profile: ${game.title}`)}&body=${encodeURIComponent(body)}`;
}
