import { rumble, setLight, type PadEvent } from "./api";
import { vivid } from "./color";
import { prefs } from "./prefs.svelte";

/** Short synthetic tones: [start Hz, end Hz, seconds, volume]. */
const TONES: Record<"move" | "ok" | "back" | "launch", [number, number, number, number][]> = {
  move: [[1150, 900, 0.028, 0.045]],
  ok: [[620, 930, 0.07, 0.07]],
  back: [[620, 410, 0.07, 0.06]],
  launch: [[262, 262, 0.5, 0.06], [392, 392, 0.55, 0.06], [523, 784, 0.7, 0.07]],
};
let ctx: AudioContext | undefined;

function tone(name: keyof typeof TONES) {
  ctx ??= new AudioContext();
  if (ctx.state === "suspended") ctx.resume();
  TONES[name].forEach(([from, to, length, volume], i) => {
    const at = ctx!.currentTime + i * 0.09;
    const osc = ctx!.createOscillator();
    const gain = ctx!.createGain();
    osc.type = "sine";
    osc.frequency.setValueAtTime(from, at);
    osc.frequency.exponentialRampToValueAtTime(to, at + length);
    gain.gain.setValueAtTime(0.0001, at);
    gain.gain.exponentialRampToValueAtTime(volume, at + 0.006);
    gain.gain.exponentialRampToValueAtTime(0.0001, at + length);
    osc.connect(gain).connect(ctx!.destination);
    osc.start(at);
    osc.stop(at + length);
  });
}

/** Sound and vibration for a pad event or a game start. */
export function feel(e: PadEvent | "launch") {
  if (prefs.rumble) {
    if (e === "launch") rumble(0.55, 220).catch(() => {});
    else if (e === "confirm") rumble(0.18, 30).catch(() => {});
  }
  if (!prefs.sound) return;
  if (e === "launch") tone("launch");
  else if (e === "up" || e === "down" || e === "left" || e === "right" || e === "prev_source" || e === "next_source") tone("move");
  else if (e === "back") tone("back");
  else tone("ok");
}

let shown = "";
/** Stick light in the strongest colour of an image. */
export async function lightFor(url: string) {
  if (!prefs.light || url === shown) return;
  const img = new Image();
  img.crossOrigin = "anonymous";
  img.src = url;
  try {
    await img.decode();
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 32;
    const c = canvas.getContext("2d", { willReadFrequently: true })!;
    c.drawImage(img, 0, 0, 32, 32);
    await setLight(vivid(c.getImageData(0, 0, 32, 32).data));
    shown = url;
  } catch {
    // No picture or no light: nothing to show.
  }
}
