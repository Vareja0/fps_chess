// Scene colours and the colour maths that checks highlights stay visible
// on them. Dark cel-shaded look (issue #32): near-black violet world, bone
// vs crimson-obsidian sides, hot accents for highlights and shot effects
// (was the bright cartoon look, docs/plans/cartoon-look.md D3, D5). Pure.

/** Scene colours, `0xRRGGBB`. */
export const PALETTE = {
  /** Bone. */
  whitePiece: 0xd8cfbd,
  /** Crimson obsidian: dark, but still reads on the dark squares. */
  blackPiece: 0x6e2a3a,
  lightSquare: 0x4a4560,
  darkSquare: 0x1c1924,
  frame: 0x121018,
  background: 0x0b0a10,
  outline: 0x050408,
  /** Sky dome, zenith to horizon. */
  skyTop: 0x1d1233,
  skyHorizon: 0x0b0a10,
  /** Duel arena: dark stone floor, wall slabs, lighter cover blocks. */
  arenaFloor: 0x24212e,
  arenaWall: 0x2b2636,
  arenaCover: 0x4b4560,
  /** Arena model (#28): stone trim (caps, bases, buttresses) and floor tile seams. */
  arenaTrim: 0x3a3448,
  arenaSeam: 0x121018,
} as const;

/** Lights (issue #32): dim cold fill, warm key, cyan rim behind the subject. */
export const LIGHTS = {
  skyFill: 0x6a5f90,
  groundFill: 0x120e18,
  key: 0xffe6d0,
  rim: 0x3ad6ff,
} as const;

/** Shot effects in the accent colours, so they pop against the dark. */
export const EFFECTS = {
  tracer: 0xff4a5e,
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
