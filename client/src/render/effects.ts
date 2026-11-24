// Gunfire effects in the cel-shaded cartoon look (plan gunfire-effects): a
// round, inked muzzle "bang" held for three drawings, flat tracers, and
// sparks plus smoke puffs where shots end. Every object comes from a fixed
// pool made once; nothing is created or disposed per shot (D12). Driven by
// time, not frames; randomness is injectable for tests (D13).
import * as THREE from "three";
import type { Vec3, WeaponKind } from "../net/protocol";
import { noOutline } from "./meshes";
import { EFFECTS, PALETTE } from "./palette";
import { toonMaterial } from "./toon";
import { casingAt, streakAt, TRACER_SPEED } from "./streak";
import type { Surface } from "../game/arena";

/** The bang's bumps: radius `1 + BUMP · sin(n·θ + φ)` (D1). */
export const BUMP = 0.1;
/** The ink layer sits this far outside the outer layer, in bang radii (D1). */
export const INK_MARGIN = 0.15;
const SEGMENTS = 48;
const MID_SCALE = 0.75;
const CORE_SCALE = 0.45;
/** Bang radius by weapon, m (D7). */
export const FLASH_RADIUS: Record<WeaponKind, number> = {
  pistol: 0.12,
  smg: 0.1,
  assault_rifle: 0.15,
  shotgun: 0.2,
  heavy: 0.24,
};
/** The own flash sits this many bang radii in front of the barrel; the enemy's a full radius (D4). */
const ATTACHED_AHEAD = 0.5;
/** Each held drawing lasts this long, ms; three drawings (D2). */
const DRAWING_MS = 30;
const DRAWING_SCALE = [1, 0.7, 0.4];
/** Muzzle light by drawing (D6). */
const LIGHT_BY_DRAWING = [6, 3, 0];
const FLASH_POOL = 4;

/** Where a flash is: a world point and direction, or a point on an object (the own gun, shooting along its −z; D5). */
export type FlashSource = { type: "world"; at: Vec3; dir: Vec3 } | { type: "attached"; obj: THREE.Object3D; local: Vec3 };

/**
 * Flat, unlit, no depth writes: stacked layers are ordered by `renderOrder`
 * (LAYER), not by depth gaps, which would fight at duel range (review).
 */
const basic = (color: number) => noOutline(new THREE.MeshBasicMaterial({ color, depthWrite: false }));
const MATERIALS = {
  ink: basic(PALETTE.outline),
  outer: basic(EFFECTS.flash),
  mid: basic(EFFECTS.flashMid),
  core: basic(EFFECTS.flashCore),
};

/** A fan of `SEGMENTS` triangles around the origin; its rim is set by `setRim`. */
function fanGeometry(): THREE.BufferGeometry {
  const g = new THREE.BufferGeometry();
  g.setAttribute("position", new THREE.BufferAttribute(new Float32Array((SEGMENTS + 1) * 3), 3));
  const index: number[] = [];
  for (let i = 0; i < SEGMENTS; i++) index.push(0, 1 + i, 1 + ((i + 1) % SEGMENTS));
  g.setIndex(index);
  return g;
}

/** Set a fan's rim to the points `at(θ)` (its centre stays at the origin). */
function setFan(g: THREE.BufferGeometry, at: (theta: number) => [number, number]): void {
  const pos = g.getAttribute("position") as THREE.BufferAttribute;
  pos.setXYZ(0, 0, 0, 0);
  for (let i = 0; i < SEGMENTS; i++) {
    const [x, y] = at((2 * Math.PI * i) / SEGMENTS);
    pos.setXYZ(1 + i, x, y, 0);
  }
  pos.needsUpdate = true;
  g.computeBoundingSphere();
}

/** Set a fan's rim to radius `r(θ)`. */
const setRim = (g: THREE.BufferGeometry, r: (theta: number) => number) =>
  setFan(g, (t) => [r(t) * Math.cos(t), r(t) * Math.sin(t)]);

/** An ellipse fan, `a` along x from its centre, `b` across (D3). */
function ellipse(a: number, b: number): THREE.BufferGeometry {
  const g = fanGeometry();
  setFan(g, (t) => [a * Math.cos(t), b * Math.sin(t)]);
  return g;
}

/** A shot within this sine of the view line is seen end-on: the camera's up picks its plane (D4). */
const ON_VIEW_LINE = 1e-3;

/** Draw order of the flat layers, back to front (after the scene's opaque meshes). */
const LAYER = { ink: 1, outer: 2, mid: 3, core: 4 };
/** A mesh drawn as layer `layer`. */
function layer<M extends THREE.Mesh>(m: M, at: keyof typeof LAYER): M {
  m.renderOrder = LAYER[at];
  return m;
}

/** A flare: an ellipse of length `len` and width `wid` (bang radii) from the bang's centre at angle `angle`, inked. */
function flare(len: number, wid: number, angle: number): THREE.Object3D {
  const g = new THREE.Group();
  g.name = "flare";
  const a = len / 2;
  const b = wid / 2;
  const ink = layer(new THREE.Mesh(ellipse(a + INK_MARGIN, b + INK_MARGIN), MATERIALS.ink), "ink");
  const outer = layer(new THREE.Mesh(ellipse(a, b), MATERIALS.outer), "outer");
  g.add(ink, outer);
  g.rotation.z = angle;
  g.position.set(a * Math.cos(angle), a * Math.sin(angle), 0);
  return g;
}

const CORE_GEOMETRY = (() => {
  const g = fanGeometry();
  setRim(g, () => CORE_SCALE);
  return g;
})();
/** The three flares, in a group whose x is the shot direction (D3). */
function flares(): THREE.Group {
  const g = new THREE.Group();
  g.name = "flares";
  g.add(flare(2.2, 0.6, 0), flare(1, 0.4, Math.PI / 3), flare(1, 0.4, -Math.PI / 3));
  return g;
}

interface Flash {
  root: THREE.Group;
  bang: THREE.Group;
  spin: THREE.Group;
  flares: THREE.Group;
  core: THREE.Mesh;
  geometry: { ink: THREE.BufferGeometry; outer: THREE.BufferGeometry; mid: THREE.BufferGeometry };
  source: FlashSource | null;
  radius: number;
  start: number;
  /** In-plane turn of drawing 0 and the extra turn of drawing 1, rad (D2). */
  spin0: number;
  spin1: number;
  live: boolean;
}

function makeFlash(): Flash {
  const geometry = { ink: fanGeometry(), outer: fanGeometry(), mid: fanGeometry() };
  const named = (m: THREE.Mesh, name: string) => ((m.name = name), m);
  const core = named(layer(new THREE.Mesh(CORE_GEOMETRY, MATERIALS.core), "core"), "core");
  const spin = new THREE.Group().add(
    named(layer(new THREE.Mesh(geometry.ink, MATERIALS.ink), "ink"), "ink"),
    named(layer(new THREE.Mesh(geometry.outer, MATERIALS.outer), "outer"), "outer"),
    named(layer(new THREE.Mesh(geometry.mid, MATERIALS.mid), "mid"), "mid"),
    core,
  );
  spin.name = "spin";
  const bang = new THREE.Group().add(spin);
  bang.name = "bang";
  const fl = flares();
  const root = new THREE.Group().add(bang, fl);
  root.name = "flash";
  root.visible = false;
  return { root, bang, spin, flares: fl, core, geometry, source: null, radius: 0, start: -Infinity, spin0: 0, spin1: 0, live: false };
}

const tmp = {
  centre: new THREE.Vector3(),
  dir: new THREE.Vector3(),
  cam: new THREE.Vector3(),
  view: new THREE.Vector3(),
  x: new THREE.Vector3(),
  y: new THREE.Vector3(),
  z: new THREE.Vector3(),
  basis: new THREE.Matrix4(),
};

// ---- tracers, sparks, puffs (D8–D11) ----

/** Each gun's tracer: length and width (m) and tint (plan bullet-effects D2). */
export const TRACER_LOOK: Record<WeaponKind, { length: number; width: number; tint: number }> = {
  pistol: { length: 1.2, width: 0.03, tint: EFFECTS.tracerPistol },
  smg: { length: 1.0, width: 0.025, tint: EFFECTS.tracerSmg },
  assault_rifle: { length: 2.0, width: 0.035, tint: EFFECTS.tracerRifle },
  heavy: { length: 2.5, width: 0.05, tint: EFFECTS.tracerHeavy },
  shotgun: { length: 0.6, width: 0.02, tint: EFFECTS.tracerShotgun },
};
/** A shot mark's diameter by gun, m (plan bullet-effects D6). */
export const MARK_SIZE: Record<WeaponKind, number> = { pistol: 0.08, smg: 0.08, assault_rifle: 0.08, heavy: 0.08, shotgun: 0.06 };
/** Stone chips off a wall or cover hit (D7): how many, size (m), speed (m/s), cone off the normal, life (ms). */
const CHIPS = [3, 5];
const CHIP_SIZE = [0.04, 0.07];
const CHIP_SPEED = [2, 4];
const CHIP_CONE = Math.PI / 3;
const CHIP_MS = 500;
const CHIP_POOL = 64;
/** A floor hit's dirt kick (D7): radius (m) and rise (m/s). */
const DIRT_RADIUS = [0.1, 0.14];
const DIRT_RISE = 0.6;
/** The hit burst (D8): radius (m), pop-in and life (ms); the body flash's length (ms). */
const BURST_RADIUS = 0.25;
const BURST_POP_MS = 40;
const BURST_MS = 150;
const BURST_POOL = 8;
const BODY_FLASH_MS = 80;
/** Casings (D9): size (m), life and fade (ms), tumble (rad/s), pool. */
const CASING_RADIUS = 0.006;
const CASING_LENGTH = 0.035;
const CASING_MS = 1500;
const CASING_FADE_MS = 300;
const CASING_SPIN = 14;
const CASING_POOL = 16;
/** A mark lies this far off its surface, m. */
const MARK_LIFT = 0.005;
const MARK_POOL = 64;
/** A mark is fully there until `MARK_HOLD_MS`, then fades out by `MARK_MS`. */
const MARK_HOLD_MS = 5000;
const MARK_MS = 6000;
/** The centre disc as a fraction of the mark. */
const MARK_CENTRE = 0.62;
/** The ink strip behind a tracer, as a multiple of its width (D2). */
const TRACER_INK = 1.6;
const TRACER_POOL = 48;
const IMPACT_MS = 250;
const SPARK_SIZE = 0.04;
const SPARK_INK = 1.3;
const SPARK_CONE = Math.PI / 3;
const SPARK_SPEED = [3, 6];
const GRAVITY = 9.8;
const SPARK_POOL = 96;
/** Sparks per impact by weapon (D10); a shotgun impact is one pellet. */
export const SPARKS: Record<WeaponKind, number> = { pistol: 6, smg: 5, assault_rifle: 7, heavy: 9, shotgun: 2 };
const PUFF_RADIUS = [0.06, 0.1];
const PUFF_SPREAD = 0.08;
const PUFF_GROW_MS = 200;
const PUFF_POOL = 48;
/** Walk dust (plan walk-dust D2, D3). */
/** A dust puff's life, ms: it pops in over `DUST_POP_MS`, then shrinks away to nothing (playtest). */
export const DUST_MS = 400;
const DUST_POP_MS = 60;
/** It stays puffy, swelling by `DUST_SWELL`, until this age, then vanishes eased in and out (playtest: not linear). */
const DUST_HOLD_MS = 180;
const DUST_SWELL = 0.1;
const DUST_LIFT = 0.03;
/** Starting drift of a footstep puff, m/s; it slows to a stop over its life. */
const DUST_RISE = 0.3;
const DUST_BACK = 0.8;
const STEP_RADIUS = [0.08, 0.12];
/** A footstep puff sits this far beside the walk line, left and right feet in turn, m. */
export const FOOT_SIDE = 0.08;
/** The landing ring: its radius, ball size and starting drift. */
export const RING_RADIUS = 0.2;
const RING_BALL = [0.1, 0.16];
const RING_OUT = 1.2;
const RING_RISE = 0.1;
const LANDING_HARD = 8;

/** When an impact starts and what it landed on (bullet-effects D3, D5, D6). */
export interface ImpactOptions {
  /** Wait this long first (the tracer's flight), ms. */
  delayMs?: number;
  /** The arena surface it hit; null or absent: no shot mark. */
  surface?: Surface | null;
}
const Z_AXIS = new THREE.Vector3(0, 0, 1);
/** An impact's scratch vectors (bullet-effects D10). */
const hit = { point: new THREE.Vector3(), back: new THREE.Vector3(), u: new THREE.Vector3(), v: new THREE.Vector3(), offset: new THREE.Vector3(), near: new THREE.Vector3() };

/** What an impact struck: the arena (sparks and smoke) or a duelist (sparks in its colour; D9). */
export type ImpactOn = { type: "world" } | { type: "body"; color: number };

/** A unit strip along x from 0 to 1, y from −½ to ½. */
const STRIP = new THREE.PlaneGeometry(1, 1).translate(0.5, 0, 0);
const tracerMaterial = (color: number) => noOutline(new THREE.MeshBasicMaterial({ color, side: THREE.DoubleSide, depthWrite: false }));
/** One tint material per gun and the shared ink, made once. */
const TRACER_TINTS = Object.fromEntries(
  Object.entries(TRACER_LOOK).map(([w, look]) => [w, tracerMaterial(look.tint)]),
) as Record<WeaponKind, THREE.MeshBasicMaterial>;
const TRACER_INK_MATERIAL = tracerMaterial(EFFECTS.tracerInk);

/** A flat 4-point star of radius 1. */
function starGeometry(): THREE.BufferGeometry {
  const g = new THREE.BufferGeometry();
  const pos: number[] = [0, 0, 0];
  for (let i = 0; i < 8; i++) {
    const a = (Math.PI * i) / 4;
    const r = i % 2 === 0 ? 1 : 0.35;
    pos.push(r * Math.cos(a), r * Math.sin(a), 0);
  }
  g.setAttribute("position", new THREE.Float32BufferAttribute(pos, 3));
  const index: number[] = [];
  for (let i = 0; i < 8; i++) index.push(0, 1 + i, 1 + ((i + 1) % 8));
  g.setIndex(index);
  return g;
}
const STAR = starGeometry();
const STAR_INK = starGeometry().scale(SPARK_INK, SPARK_INK, 1);
const PUFF_GEOMETRY = new THREE.IcosahedronGeometry(1, 1);
/** The hit burst: a flat 8-point star of radius 1 and its light rim (bullet-effects D8, N6). */
const BURST = (() => {
  const g = new THREE.BufferGeometry();
  const pos: number[] = [0, 0, 0];
  for (let i = 0; i < 16; i++) {
    const a = (Math.PI * i) / 8;
    const r = i % 2 === 0 ? 1 : 0.45;
    pos.push(r * Math.cos(a), r * Math.sin(a), 0);
  }
  g.setAttribute("position", new THREE.Float32BufferAttribute(pos, 3));
  const index: number[] = [];
  for (let i = 0; i < 16; i++) index.push(0, 1 + i, 1 + ((i + 1) % 16));
  g.setIndex(index);
  return g;
})();
const BURST_INK = BURST.clone().scale(SPARK_INK, SPARK_INK, 1);
const BURST_RIM_MATERIAL = basic(EFFECTS.flashCore);
/** A casing: a small brass cylinder, and a slightly larger dark shell behind it as its ink. */
const CASING = new THREE.CylinderGeometry(CASING_RADIUS, CASING_RADIUS, CASING_LENGTH, 8);
const CASING_INK = new THREE.CylinderGeometry(CASING_RADIUS * 1.6, CASING_RADIUS * 1.6, CASING_LENGTH * 1.15, 8);
/** A stone chip: a flat, uneven triangle of size ~1, and its ink outline. */
const SHARD = new THREE.BufferGeometry().setAttribute("position", new THREE.Float32BufferAttribute([0, 0.6, 0, -0.5, -0.35, 0, 0.45, -0.45, 0], 3));
const SHARD_INK = SHARD.clone().scale(SPARK_INK, SPARK_INK, 1);
const CHIP_MATERIAL = noOutline(new THREE.MeshBasicMaterial({ color: EFFECTS.chip, side: THREE.DoubleSide, depthWrite: false }));
/** A shot mark of diameter 1 facing +z: a centre disc inside a chipped rim (eight notches). */
const MARK_CENTRE_GEOMETRY = new THREE.CircleGeometry(MARK_CENTRE / 2, 16);
const MARK_RIM_GEOMETRY = (() => {
  const g = new THREE.RingGeometry(MARK_CENTRE / 2, 0.5, 16, 1);
  const pos = g.attributes.position;
  for (let i = 0; i < pos.count; i++) {
    const [x, y] = [pos.getX(i), pos.getY(i)];
    const r = Math.hypot(x, y);
    if (r > MARK_CENTRE / 2 + 1e-6) {
      const a = Math.atan2(y, x);
      const k = 1 - 0.18 * Math.max(0, Math.cos(8 * a)); // notched outer edge
      pos.setXY(i, x * k, y * k);
    }
  }
  return g;
})();

/** One spark material per colour, shared. */
const sparkMaterials = new Map<number, THREE.MeshBasicMaterial>();
const sparkMaterial = (color: number) => {
  let m = sparkMaterials.get(color);
  if (!m) sparkMaterials.set(color, (m = basic(color)));
  return m;
};

interface Timed {
  obj: THREE.Object3D;
  start: number;
  live: boolean;
  /** How long it shows from `start`, ms. */
  lifeMs: number;
}
interface Tracer extends Timed {
  face: THREE.Mesh;
  origin: THREE.Vector3;
  dir: THREE.Vector3;
  length: number;
  /** This gun's tracer length and width (D2). */
  look: { length: number; width: number };
}
interface Casing extends Timed {
  from: [number, number, number];
  vel: [number, number, number];
  spin: THREE.Vector3;
  materials: THREE.MeshBasicMaterial[];
}
interface Burst extends Timed {
  face: THREE.Mesh;
}
interface Chip extends Timed {
  from: THREE.Vector3;
  vel: THREE.Vector3;
  spin: THREE.Vector3;
  size: number;
}
interface Mark extends Timed {
  materials: THREE.MeshBasicMaterial[];
}
interface Spark extends Timed {
  face: THREE.Mesh;
  from: THREE.Vector3;
  vel: THREE.Vector3;
}
interface Puff extends Timed {
  obj: THREE.Mesh;
  radius: number;
  from: THREE.Vector3;
  /** Drift, m/s (dust rises and spreads; impact smoke stays put). */
  drift: THREE.Vector3;
  growMs: number;
  /** A dust kick: pops in, then shrinks away while its drift slows (else impact smoke: swells, then pops). */
  kick: boolean;
}

/**
 * A dust kick's size over its life, as a fraction of its radius: pops in from
 * half size (eased out) over `popMs`, holds puffy while swelling by
 * `DUST_SWELL` until `DUST_HOLD_MS`, then vanishes along a smoothstep, slow to
 * start, fastest mid-way, tapering to nothing at `lifeMs`.
 */
function kickScale(age: number, popMs: number, lifeMs: number): number {
  const easeOut = (t: number) => 1 - (1 - t) * (1 - t);
  if (age < popMs) return 0.5 + 0.5 * easeOut(age / popMs);
  if (age < DUST_HOLD_MS) return 1 + DUST_SWELL * easeOut((age - popMs) / (DUST_HOLD_MS - popMs));
  const v = Math.min(1, (age - DUST_HOLD_MS) / (lifeMs - DUST_HOLD_MS));
  return (1 + DUST_SWELL) * (1 - v * v * (3 - 2 * v));
}

/**
 * A free item at `now` (never used, or past its life), else the oldest live one (D12), set to start at `start`
 * (later than `now` for an impact waiting for its tracer: hidden until then, and the newest, so not taken back
 * before older ones; bullet-effects N2).
 */
function take<T extends Timed>(pool: T[], now: number, start = now): T {
  const f = pool.find((x) => !x.live || now - x.start >= x.lifeMs) ?? pool.reduce((a, b) => (b.start < a.start ? b : a));
  f.start = start;
  f.live = true;
  f.obj.visible = start <= now;
  return f;
}

/** A live item that has not started yet stays hidden; true once it shows (bullet-effects N2). */
function started(x: Timed, now: number): boolean {
  x.obj.visible = now >= x.start;
  return x.obj.visible;
}

/** Hide an item past its life; true while it is still showing. */
function alive(x: Timed, now: number): boolean {
  if (x.live && now - x.start >= x.lifeMs) {
    x.live = false;
    x.obj.visible = false;
  }
  return x.live;
}

/**
 * Turn a flat shape whose x runs along `along` so its face is towards the
 * camera as far as it can (axial billboard, D4); on the view line the
 * camera's up picks the plane.
 */
function axialFacing(q: THREE.Quaternion, along: THREE.Vector3, centre: THREE.Vector3, cam: THREE.Vector3, camera: THREE.Camera): void {
  const x = tmp.x.copy(along);
  const z = tmp.z.copy(cam).sub(centre);
  z.addScaledVector(x, -x.dot(z));
  if (z.lengthSq() < ON_VIEW_LINE ** 2 * Math.max(1e-12, cam.distanceToSquared(centre))) {
    z.set(0, 1, 0).transformDirection(camera.matrixWorld);
    z.addScaledVector(x, -x.dot(z));
    if (z.lengthSq() < 1e-12) z.set(Math.abs(x.y) < 0.9 ? 0 : 1, Math.abs(x.y) < 0.9 ? 1 : 0, 0);
    z.addScaledVector(x, -x.dot(z)); // square to the shot, whichever fallback
  }
  z.normalize();
  const y = tmp.y.crossVectors(z, x);
  q.setFromRotationMatrix(tmp.basis.makeBasis(x, y, z));
}

export class Effects {
  /** Every effect object; added to the scene once. */
  readonly group = new THREE.Group();
  /** The muzzle light, stepped with the latest flash (D6). */
  readonly light = new THREE.PointLight(EFFECTS.flash, 0, 8);
  private flashes: Flash[] = [];
  private tracers: Tracer[] = [];
  private sparks: Spark[] = [];
  private puffs: Puff[] = [];
  private marks: Mark[] = [];
  private chips: Chip[] = [];
  private bursts: Burst[] = [];
  private casings: Casing[] = [];
  /** When each body flash in flight or showing starts (bullet-effects D8): hits land at their own times. */
  private flashStarts: number[] = [];
  /** Which foot the next footstep puff is beside: 1 or −1. */
  private foot = 1;

  constructor(private rand: () => number = Math.random) {
    this.group.add(this.light);
    for (let i = 0; i < FLASH_POOL; i++) {
      const f = makeFlash();
      this.flashes.push(f);
      this.group.add(f.root);
    }
    const hidden = <O extends THREE.Object3D>(o: O, name: string) => {
      o.name = name;
      o.visible = false;
      this.group.add(o);
      return o;
    };
    for (let i = 0; i < TRACER_POOL; i++) {
      const face = layer(new THREE.Mesh(STRIP, TRACER_TINTS.pistol), "outer");
      face.name = "face";
      const ink = layer(new THREE.Mesh(STRIP, TRACER_INK_MATERIAL), "ink");
      ink.name = "ink";
      ink.scale.y = TRACER_INK;
      const obj = hidden(new THREE.Group().add(ink, face), "tracer");
      this.tracers.push({
        obj,
        face,
        start: -Infinity,
        live: false,
        lifeMs: 0,
        origin: new THREE.Vector3(),
        dir: new THREE.Vector3(),
        length: 0,
        look: TRACER_LOOK.pistol,
      });
    }
    for (let i = 0; i < SPARK_POOL; i++) {
      const face = layer(new THREE.Mesh(STAR, sparkMaterial(EFFECTS.spark)), "outer");
      face.name = "face";
      const obj = hidden(new THREE.Group().add(layer(new THREE.Mesh(STAR_INK, MATERIALS.ink), "ink"), face), "spark");
      this.sparks.push({ obj, face, start: -Infinity, live: false, lifeMs: IMPACT_MS, from: new THREE.Vector3(), vel: new THREE.Vector3() });
    }
    for (let i = 0; i < CASING_POOL; i++) {
      // Own materials per casing, made once: each fades on its own.
      const ink = noOutline(new THREE.MeshBasicMaterial({ color: EFFECTS.tracerInk, side: THREE.BackSide, transparent: true }));
      const brass = noOutline(new THREE.MeshBasicMaterial({ color: EFFECTS.casing, transparent: true }));
      const obj = hidden(new THREE.Group().add(new THREE.Mesh(CASING_INK, ink), new THREE.Mesh(CASING, brass)), "casing");
      this.casings.push({ obj, start: -Infinity, live: false, lifeMs: CASING_MS, from: [0, 0, 0], vel: [0, 0, 0], spin: new THREE.Vector3(), materials: [ink, brass] });
    }
    for (let i = 0; i < BURST_POOL; i++) {
      const face = layer(new THREE.Mesh(BURST, sparkMaterial(EFFECTS.spark)), "outer");
      face.name = "face";
      const ink = layer(new THREE.Mesh(BURST_INK, BURST_RIM_MATERIAL), "ink");
      ink.name = "ink";
      const obj = hidden(new THREE.Group().add(ink, face), "burst");
      this.bursts.push({ obj, face, start: -Infinity, live: false, lifeMs: BURST_MS });
    }
    for (let i = 0; i < CHIP_POOL; i++) {
      const face = layer(new THREE.Mesh(SHARD, CHIP_MATERIAL), "outer");
      const obj = hidden(new THREE.Group().add(layer(new THREE.Mesh(SHARD_INK, MATERIALS.ink), "ink"), face), "chip");
      this.chips.push({ obj, start: -Infinity, live: false, lifeMs: CHIP_MS, from: new THREE.Vector3(), vel: new THREE.Vector3(), spin: new THREE.Vector3(), size: 0 });
    }
    for (let i = 0; i < MARK_POOL; i++) {
      // Own materials per mark, made once: each fades on its own.
      const flat = (color: number) => noOutline(new THREE.MeshBasicMaterial({ color, transparent: true, depthWrite: false, polygonOffset: true, polygonOffsetFactor: -1, polygonOffsetUnits: -1 }));
      const centre = flat(EFFECTS.markCentre);
      const rim = flat(EFFECTS.markRim);
      const obj = hidden(
        new THREE.Group().add(layer(new THREE.Mesh(MARK_CENTRE_GEOMETRY, centre), "outer"), layer(new THREE.Mesh(MARK_RIM_GEOMETRY, rim), "ink")),
        "mark",
      );
      this.marks.push({ obj, start: -Infinity, live: false, lifeMs: MARK_MS, materials: [centre, rim] });
    }
    for (let i = 0; i < PUFF_POOL; i++) {
      const obj = hidden(new THREE.Mesh(PUFF_GEOMETRY, toonMaterial(EFFECTS.smoke)), "puff");
      this.puffs.push({ obj, start: -Infinity, live: false, lifeMs: IMPACT_MS, radius: 0, from: new THREE.Vector3(), drift: new THREE.Vector3(), growMs: PUFF_GROW_MS, kick: false });
    }
  }

  /**
   * A tracer flying from `origin` along `dir` to the shot's end at `length` m, in `weapon`'s look (bullet-effects
   * D1, D2); it lives until its tail reaches the end. Returns its object (tests).
   */
  tracer(origin: Vec3, dir: Vec3, length: number, weapon: WeaponKind, now: number): THREE.Object3D {
    const t = take(this.tracers, now);
    const look = TRACER_LOOK[weapon];
    t.origin.set(...origin);
    t.dir.set(...dir).normalize();
    t.length = length;
    t.look = look;
    t.face.material = TRACER_TINTS[weapon];
    t.lifeMs = length > 0 ? (1000 * (length + look.length)) / TRACER_SPEED : 0;
    t.obj.visible = false; // shown by update() once it is under way
    return t.obj;
  }

  /**
   * Sparks, and smoke on the arena, where a shot ended (D9–D11); with `opts`, starting `delayMs` later (when its
   * tracer arrives) and leaving a shot mark on `surface` (bullet-effects D3, D6).
   */
  impact(at: Vec3, dir: Vec3, on: ImpactOn, weapon: WeaponKind, now: number, opts: ImpactOptions = {}): void {
    const start = now + Math.max(0, opts.delayMs ?? 0);
    if (on.type === "body") {
      // A hit burst in the piece's colour and the body flash, instead of sparks (bullet-effects D8).
      const b = take(this.bursts, now, start);
      b.face.material = sparkMaterial(on.color);
      b.obj.position.set(...at);
      b.obj.scale.setScalar(0);
      // Forget flashes already over, keep the rest: an earlier pending hit still flashes.
      this.flashStarts = this.flashStarts.filter((t) => now - t < BODY_FLASH_MS);
      this.flashStarts.push(start);
      return;
    }
    if (opts.surface) this.mark(at, opts.surface.normal, MARK_SIZE[weapon], now, start);
    // Scratch vectors, no allocation per shot (bullet-effects D10).
    const point = hit.point.set(...at);
    const back = hit.back.set(...dir).normalize().negate();
    // Two axes square to `back`, for the cone.
    const u = hit.u.set(Math.abs(back.y) < 0.9 ? 0 : 1, Math.abs(back.y) < 0.9 ? 1 : 0, 0).cross(back).normalize();
    const v = hit.v.crossVectors(back, u);
    const material = sparkMaterial(EFFECTS.spark);
    for (let i = 0; i < SPARKS[weapon]; i++) {
      const s = take(this.sparks, now, start);
      s.face.material = material;
      const cosA = 1 - this.rand() * (1 - Math.cos(SPARK_CONE));
      const sinA = Math.sqrt(1 - cosA * cosA);
      const around = this.rand() * 2 * Math.PI;
      const speed = SPARK_SPEED[0] + this.rand() * (SPARK_SPEED[1] - SPARK_SPEED[0]);
      s.vel
        .copy(back)
        .multiplyScalar(cosA)
        .addScaledVector(u, sinA * Math.cos(around))
        .addScaledVector(v, sinA * Math.sin(around))
        .multiplyScalar(speed);
      s.from.copy(point);
      s.obj.position.copy(point);
    }
    const surface = opts.surface ?? null;
    if (surface?.kind === "floor") {
      // The floor: a dirt kick, no smoke (D7, N4).
      const radius = DIRT_RADIUS[0] + this.rand() * (DIRT_RADIUS[1] - DIRT_RADIUS[0]);
      this.puff(point, radius, tmp.y.set(0, DIRT_RISE, 0), DUST_POP_MS, DUST_MS, EFFECTS.dirt, now, true, start);
      return;
    }
    if (surface) this.chipsOff(point, surface.normal, now, start);
    const count = weapon === "shotgun" ? 1 : 2 + Math.floor(this.rand() * 2);
    for (let i = 0; i < count; i++) {
      const radius = PUFF_RADIUS[0] + this.rand() * (PUFF_RADIUS[1] - PUFF_RADIUS[0]);
      const at = this.near(point, PUFF_SPREAD);
      this.puff(at, radius, new THREE.Vector3(), PUFF_GROW_MS, IMPACT_MS, EFFECTS.smoke, now, false, start);
    }
  }

  /** Dust at a footstep: one puff beside the foot, feet in turn, skidding back against the walk `dir` `[x, z]` (plan walk-dust D2). */
  footstep(feet: Vec3, dir: [number, number], now: number): void {
    this.foot = -this.foot;
    const side = FOOT_SIDE * this.foot;
    const at = new THREE.Vector3(feet[0] - dir[1] * side, feet[1] + DUST_LIFT, feet[2] + dir[0] * side);
    const drift = new THREE.Vector3(-dir[0] * DUST_BACK, DUST_RISE, -dir[1] * DUST_BACK);
    const radius = STEP_RADIUS[0] + this.rand() * (STEP_RADIUS[1] - STEP_RADIUS[0]);
    this.puff(at, radius, drift, DUST_POP_MS, DUST_MS, EFFECTS.dust, now, true);
  }

  /** A ring of dust spreading along the ground at a landing; more puffs and bigger for a harder fall (D3). */
  landing(feet: Vec3, fallSpeed: number, now: number): void {
    const n = fallSpeed >= LANDING_HARD ? 8 : 6;
    const size = 0.7 + 0.3 * Math.min(1, fallSpeed / 10);
    const turn = this.rand() * 2 * Math.PI;
    for (let i = 0; i < n; i++) {
      const a = turn + (2 * Math.PI * i) / n;
      const [c, s] = [Math.cos(a), Math.sin(a)];
      const at = new THREE.Vector3(feet[0] + RING_RADIUS * c, feet[1] + DUST_LIFT, feet[2] + RING_RADIUS * s);
      const drift = new THREE.Vector3(RING_OUT * c, RING_RISE, RING_OUT * s);
      const radius = (RING_BALL[0] + this.rand() * (RING_BALL[1] - RING_BALL[0])) * size;
      this.puff(at, radius, drift, DUST_POP_MS, DUST_MS, EFFECTS.dust, now, true);
    }
  }

  /** A random point within `spread` of `at`. */
  private near(at: THREE.Vector3, spread: number): THREE.Vector3 {
    const d = hit.offset.set(this.rand() * 2 - 1, this.rand() * 2 - 1, this.rand() * 2 - 1);
    if (d.lengthSq() > 1) d.normalize();
    return hit.near.copy(at).addScaledVector(d, spread); // copied by the puff
  }

  /** One smoke or dust ball from the pool (D5): its colour, start, drift, swell and life are its own. */
  private puff(
    at: THREE.Vector3,
    radius: number,
    drift: THREE.Vector3,
    growMs: number,
    lifeMs: number,
    color: number,
    now: number,
    kick = false,
    start = now,
  ): void {
    const p = take(this.puffs, now, start);
    p.obj.material = toonMaterial(color);
    p.radius = radius;
    p.from.copy(at);
    p.drift.copy(drift);
    p.growMs = growMs;
    p.lifeMs = lifeMs;
    p.kick = kick;
    p.obj.position.copy(at);
    p.obj.scale.setScalar(radius * 0.4);
  }

  /** 3–5 stone chips thrown off a surface facing `normal`, from `start` (bullet-effects D7). */
  private chipsOff(point: THREE.Vector3, normal: Vec3, now: number, start: number): void {
    const n = tmp.z.set(...normal).normalize();
    const u = tmp.x.set(Math.abs(n.y) < 0.9 ? 0 : 1, Math.abs(n.y) < 0.9 ? 1 : 0, 0).cross(n).normalize();
    const v = tmp.y.crossVectors(n, u);
    const count = CHIPS[0] + Math.floor(this.rand() * (CHIPS[1] - CHIPS[0] + 1));
    for (let i = 0; i < count; i++) {
      const c = take(this.chips, now, start);
      const cosA = 1 - this.rand() * (1 - Math.cos(CHIP_CONE));
      const sinA = Math.sqrt(1 - cosA * cosA);
      const around = this.rand() * 2 * Math.PI;
      const speed = CHIP_SPEED[0] + this.rand() * (CHIP_SPEED[1] - CHIP_SPEED[0]);
      c.vel
        .copy(n)
        .multiplyScalar(cosA)
        .addScaledVector(u, sinA * Math.cos(around))
        .addScaledVector(v, sinA * Math.sin(around))
        .multiplyScalar(speed);
      c.from.copy(point);
      c.obj.position.copy(point);
      c.spin.set(this.rand() * 20 - 10, this.rand() * 20 - 10, this.rand() * 20 - 10);
      c.size = CHIP_SIZE[0] + this.rand() * (CHIP_SIZE[1] - CHIP_SIZE[0]);
      c.obj.scale.setScalar(c.size);
    }
  }

  /** A shot mark of `size` at `at` on a surface facing `normal`, from `start` (bullet-effects D6). */
  private mark(at: Vec3, normal: Vec3, size: number, now: number, start: number): void {
    const m = take(this.marks, now, start);
    const n = tmp.dir.set(...normal).normalize();
    m.obj.position.set(...at).addScaledVector(n, MARK_LIFT);
    m.obj.quaternion.setFromUnitVectors(Z_AXIS, n);
    m.obj.rotateZ(this.rand() * 2 * Math.PI);
    m.obj.scale.setScalar(size);
    for (const mat of m.materials) mat.opacity = 1;
  }

  /** A spent casing thrown from `from` at `vel` (m/s), world space (bullet-effects D9); returns it (tests). */
  casing(from: Vec3, vel: Vec3, now: number): THREE.Object3D {
    const c = take(this.casings, now);
    c.from = [from[0], from[1], from[2]];
    c.vel = [vel[0], vel[1], vel[2]];
    c.spin.set(this.rand() * 2 - 1, this.rand() * 2 - 1, this.rand() * 2 - 1).normalize().multiplyScalar(CASING_SPIN);
    c.obj.position.set(...from);
    for (const m of c.materials) m.opacity = 1;
    return c.obj;
  }

  /** The opponent's body is flashing white at `now` (bullet-effects D8). */
  bodyFlashing(now: number): boolean {
    return this.flashStarts.some((t) => now >= t && now - t < BODY_FLASH_MS);
  }

  /** Hide every effect (leaving a duel). */
  clear(): void {
    for (const f of this.flashes) {
      f.live = false;
      f.root.visible = false;
    }
    this.flashStarts.length = 0;
    for (const x of [...this.tracers, ...this.sparks, ...this.puffs, ...this.marks, ...this.chips, ...this.bursts, ...this.casings]) {
      x.live = false;
      x.obj.visible = false;
    }
    this.light.intensity = 0;
  }

  /** A muzzle flash from `source`, sized for `weapon`; returns its root (tests). */
  flash(source: FlashSource, weapon: WeaponKind, now: number): THREE.Object3D {
    // Free: never used, or past its last drawing at `now` even if no frame ran (D12).
    const done = (x: Flash) => !x.live || now - x.start >= DRAWING_MS * DRAWING_SCALE.length;
    const f = this.flashes.find(done) ?? this.flashes.reduce((a, b) => (b.start < a.start ? b : a));
    const n = 6 + Math.floor(this.rand() * 3);
    const phi = this.rand() * 2 * Math.PI;
    const r = (theta: number) => 1 + BUMP * Math.sin(n * theta + phi);
    setRim(f.geometry.outer, r);
    setRim(f.geometry.mid, (t) => MID_SCALE * r(t));
    setRim(f.geometry.ink, (t) => r(t) + INK_MARGIN);
    f.spin0 = this.rand() * 2 * Math.PI;
    f.spin1 = ((20 + this.rand() * 20) * Math.PI) / 180;
    f.source = source;
    f.radius = FLASH_RADIUS[weapon];
    f.start = now;
    f.live = true;
    f.root.visible = true;
    return f.root;
  }

  /** Step every effect to `now` and turn the flat ones to `camera`. */
  update(now: number, camera: THREE.Camera): void {
    camera.updateWorldMatrix(true, false);
    const cam = tmp.cam.setFromMatrixPosition(camera.matrixWorld);
    let latest: Flash | null = null;
    for (const f of this.flashes) {
      if (!f.live) continue;
      const drawing = Math.max(0, Math.floor((now - f.start) / DRAWING_MS));
      if (drawing >= DRAWING_SCALE.length) {
        f.live = false;
        f.root.visible = false;
        continue;
      }
      if (!latest || f.start > latest.start) latest = f;
      this.place(f, camera, cam);
      f.bang.scale.setScalar(f.radius * DRAWING_SCALE[drawing]);
      f.spin.rotation.z = f.spin0 + (drawing >= 1 ? f.spin1 : 0);
      f.core.visible = drawing < 2;
      f.flares.visible = drawing === 0;
      f.flares.scale.setScalar(f.radius);
    }
    for (const t of this.tracers) {
      if (!alive(t, now)) continue;
      const s = streakAt((now - t.start) / 1000, t.length, t.look.length);
      if (!s || s.head - s.tail <= 0) {
        t.obj.visible = false;
        if (!s) t.live = false;
        continue;
      }
      t.obj.visible = true;
      t.obj.position.copy(t.origin).addScaledVector(t.dir, s.tail);
      axialFacing(t.obj.quaternion, t.dir, tmp.centre.copy(t.origin).addScaledVector(t.dir, (s.tail + s.head) / 2), cam, camera);
      t.obj.scale.set(s.head - s.tail, t.look.width, 1);
    }
    for (const s of this.sparks) {
      if (!alive(s, now) || !started(s, now)) continue;
      const sec = Math.max(0, now - s.start) / 1000;
      s.obj.position.copy(s.from).addScaledVector(s.vel, sec);
      s.obj.position.y -= 0.5 * GRAVITY * sec * sec;
      s.obj.lookAt(cam);
      s.obj.scale.setScalar(SPARK_SIZE * (1 - (sec * 1000) / IMPACT_MS));
    }
    for (const c of this.casings) {
      if (!alive(c, now)) continue;
      const sec = (now - c.start) / 1000;
      c.obj.position.set(...casingAt(sec, c.from, c.vel));
      // Tumbling while it flies; lying still once it has landed for good.
      if (c.obj.position.y > 0 || sec < 0.1) c.obj.rotation.set(c.spin.x * sec, c.spin.y * sec, c.spin.z * sec);
      const fade = Math.min(1, Math.max(0, (now - c.start - (CASING_MS - CASING_FADE_MS)) / CASING_FADE_MS));
      for (const m of c.materials) m.opacity = 1 - fade;
    }
    for (const b of this.bursts) {
      if (!alive(b, now) || !started(b, now)) continue;
      const age = now - b.start;
      const grow = age < BURST_POP_MS ? age / BURST_POP_MS : 1 - (age - BURST_POP_MS) / (BURST_MS - BURST_POP_MS);
      b.obj.scale.setScalar(BURST_RADIUS * Math.max(0, grow));
      b.obj.lookAt(cam);
    }
    for (const c of this.chips) {
      if (!alive(c, now) || !started(c, now)) continue;
      const sec = (now - c.start) / 1000;
      c.obj.position.copy(c.from).addScaledVector(c.vel, sec);
      c.obj.position.y -= 0.5 * GRAVITY * sec * sec;
      c.obj.rotation.set(c.spin.x * sec, c.spin.y * sec, c.spin.z * sec);
    }
    for (const m of this.marks) {
      if (!alive(m, now) || !started(m, now)) continue;
      const fade = Math.min(1, Math.max(0, (now - m.start - MARK_HOLD_MS) / (MARK_MS - MARK_HOLD_MS)));
      for (const mat of m.materials) mat.opacity = 1 - fade;
    }
    for (const p of this.puffs) {
      if (!alive(p, now) || !started(p, now)) continue;
      const age = Math.max(0, now - p.start);
      if (p.kick) {
        // Dust: the drift slows to a stop over the life; pop in, then shrink away to nothing.
        const u = Math.min(1, age / p.lifeMs);
        p.obj.position.copy(p.from).addScaledVector(p.drift, (p.lifeMs / 1000) * (u - (u * u) / 2));
        p.obj.scale.setScalar(p.radius * kickScale(age, p.growMs, p.lifeMs));
      } else {
        const grow = Math.min(1, age / p.growMs);
        p.obj.position.copy(p.from).addScaledVector(p.drift, age / 1000);
        p.obj.scale.setScalar(p.radius * (0.4 + 0.6 * grow));
      }
    }
    if (latest) {
      const drawing = Math.max(0, Math.floor((now - latest.start) / DRAWING_MS));
      this.light.position.copy(latest.root.position);
      this.light.intensity = LIGHT_BY_DRAWING[drawing];
    } else {
      this.light.intensity = 0;
    }
    this.group.updateMatrixWorld(true);
  }

  /** Put a flash at its source and face it to the camera (D4, D5). */
  private place(f: Flash, camera: THREE.Camera, cam: THREE.Vector3): void {
    const src = f.source!;
    const centre = tmp.centre;
    const dir = tmp.dir;
    if (src.type === "world") {
      dir.set(...src.dir).normalize();
      centre.set(...src.at).addScaledVector(dir, f.radius);
    } else {
      src.obj.updateWorldMatrix(true, false);
      centre.set(...src.local).applyMatrix4(src.obj.matrixWorld);
      dir.set(0, 0, -1).transformDirection(src.obj.matrixWorld);
      centre.addScaledVector(dir, ATTACHED_AHEAD * f.radius); // clear of the gun (D4)
    }
    f.root.position.copy(centre);
    f.root.updateMatrixWorld(true);
    f.bang.lookAt(cam);

    axialFacing(f.flares.quaternion, dir, centre, cam, camera);
  }
}
