// Scene colours and the colour maths that checks highlights stay visible
// on them. Dark cel-shaded look (issue #32): near-black violet world, bone
// vs crimson-obsidian sides, hot accents for highlights and shot effects
// (was the bright cartoon look, docs/plans/cartoon-look.md D3, D5). Pure.

/**
 * The fixed scene colours, `0xRRGGBB`: the outline. The board, pieces, sky,
 * arena and lights are the **Board theme**'s (`theme.ts`, plan board-themes).
 */
export const PALETTE = {
  outline: 0x050408,
} as const;

/** Shot effects in the accent colours, so they pop against the dark. */
export const EFFECTS = {
  /** Tracer tints by gun and the tracers' dark ink edge (plan bullet-effects D2). */
  tracerPistol: 0xffd27a,
  tracerSmg: 0xffe9a0,
  tracerRifle: 0xff9a4a,
  tracerHeavy: 0xff5a3a,
  tracerShotgun: 0xfff0c0,
  tracerInk: 0x2a1a12,
  /** A shot mark: a dark centre in a light chipped rim (plan bullet-effects D6, D11). */
  markCentre: 0x1a1418,
  markRim: 0xd8cfc0,
  /** Stone chips off cover and walls, and the dirt a floor hit kicks up (plan bullet-effects D7). */
  chip: 0xdcd5c8,
  dirt: 0xd9c9a3,
  /** The own gun's spent casings (plan bullet-effects D9). */
  casing: 0xd4a23a,
  /** Muzzle flash layers, outside in (plan gunfire-effects D1): orange-red, yellow, white-hot. */
  flash: 0xff6a3a,
  flashMid: 0xffd23a,
  flashCore: 0xfff6e0,
  /** Impact sparks on walls and floor, and the smoke puffs (D10, D11). */
  spark: 0xffb02e,
  smoke: 0x5a5468,
  /** Walk dust (plan walk-dust D4, playtest): a soft white cartoon cloud. */
  dust: 0xf2eee8,
} as const;

/** Square highlight colours. */
export const HIGHLIGHT = {
  check: 0xff2a4a,
  selected: 0x2ad8ff,
  lastMove: 0xffa62b,
  target: 0x3dffa0,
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
