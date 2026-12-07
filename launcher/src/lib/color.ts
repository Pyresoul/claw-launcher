/** Strongest colour of RGBA pixels, at full saturation for an LED. Grey pictures give a soft white. */
export function vivid(px: ArrayLike<number>): [number, number, number] {
  const hues = new Array(24).fill(0).map(() => ({ weight: 0, sum: [0, 0, 0] }));
  for (let i = 0; i + 3 < px.length; i += 4) {
    const [r, g, b] = [px[i], px[i + 1], px[i + 2]];
    const max = Math.max(r, g, b);
    const d = max - Math.min(r, g, b);
    if (d < 30) continue;
    const h = max === r ? ((g - b) / d + 6) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
    const bin = hues[Math.floor(h * 4) % 24];
    const weight = (d * d) / max;
    bin.weight += weight;
    [r, g, b].forEach((v, k) => (bin.sum[k] += v * weight));
  }
  const best = hues.reduce((a, b) => (b.weight > a.weight ? b : a));
  if (best.weight === 0) return [150, 150, 150];
  const max = Math.max(...best.sum);
  const min = Math.min(...best.sum);
  return best.sum.map((v) => Math.round(((v - min) / (max - min)) * 255)) as [number, number, number];
}
