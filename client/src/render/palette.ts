// Cartoon look colours and the colour maths that checks highlights stay
// visible on them (plan: docs/plans/cartoon-look.md, D3, D5). Pure.

/** Scene colours, `0xRRGGBB`. */
export const PALETTE = {
  whitePiece: 0xf4efe6,
  blackPiece: 0x3a3f4b,
  lightSquare: 0xf3e3b5,
  darkSquare: 0x7fa65a,
  frame: 0x5b3a29,
  background: 0x8fd3f0,
  outline: 0x1a1a1a,
  /** Duel arena (plan arena D7): floor darker than the dark squares, inner cover light wood. */
  arenaFloor: 0x5e8a45,
  arenaCover: 0xc8a16b,
} as const;

/** Square highlight colours. */
export const HIGHLIGHT = {
  check: 0xff3b3b,
  selected: 0x1e90ff,
  lastMove: 0xffd000,
  target: 0x00c46a,
} as const;

/** Opacity of square tints (check, selected, last move) and target discs. */
export const TILE_OPACITY = 0.55;
export const TARGET_OPACITY = 0.85;

const channels = (c: number): [number, number, number] => [(c >> 16) & 0xff, (c >> 8) & 0xff, c & 0xff];

/** `over` drawn at `opacity` on top of `under`. */
export function blend(over: number, under: number, opacity: number): number {
  const o = channels(over);
  const u = channels(under);
  const [r, g, b] = o.map((v, i) => Math.round(v * opacity + u[i] * (1 - opacity)));
  return (r << 16) | (g << 8) | b;
}

/** sRGB colour to CIE Lab (D65). */
function lab(c: number): [number, number, number] {
  const [r, g, b] = channels(c).map((v) => {
    const s = v / 255;
    return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  });
  const x = (0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.95047;
  const y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
  const z = (0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.08883;
  const f = (t: number) => (t > 0.008856 ? Math.cbrt(t) : 7.787 * t + 16 / 116);
  return [116 * f(y) - 16, 500 * (f(x) - f(y)), 200 * (f(y) - f(z))];
}

/** Perceptual colour difference (CIE76 ΔE): ~2 just noticeable, 100 = white vs black. */
export function deltaE(a: number, b: number): number {
  const la = lab(a);
  const lb = lab(b);
  return Math.hypot(la[0] - lb[0], la[1] - lb[1], la[2] - lb[2]);
}
