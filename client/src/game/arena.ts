// Client-side arena maths for own tracers (plan: docs/plans/arena.md, D5):
// where a shot would meet the walls and cover, ignoring the enemy — the
// server decides hits. Mirror of `ray_box` and `obstacle_distance` in
// `server/src/game/duel/combat.rs` (and `ray_ramp`, plan ramps D7). Pure.
import type { Aabb, Ramp, Vec3 } from "../net/protocol";

/** A shot that meets nothing flies this far (mirror of `MAX_SHOT_RANGE`). */
export const MAX_SHOT_RANGE = 100;

/**
 * Distance along the ray from `origin` (direction `dir`) to where it enters
 * `b`, or null if it misses (the slab test, as on the server).
 */
export function rayBox(origin: Vec3, dir: Vec3, b: Aabb): number | null {
  return slabs(origin, dir, b)?.[0] ?? null;
}

/** The ray parameter range [lo, hi] (from 0) inside the box, or null (mirror of `slabs`). */
function slabs(origin: Vec3, dir: Vec3, b: Aabb): [number, number] | null {
  let lo = 0;
  let hi = Infinity;
  for (let i = 0; i < 3; i++) {
    if (Math.abs(dir[i]) < 1e-9) {
      if (origin[i] < b.min[i] || origin[i] > b.max[i]) return null;
    } else {
      const t0 = (b.min[i] - origin[i]) / dir[i];
      const t1 = (b.max[i] - origin[i]) / dir[i];
      lo = Math.max(lo, Math.min(t0, t1));
      hi = Math.min(hi, Math.max(t0, t1));
    }
  }
  return lo <= hi ? [lo, hi] : null;
}

/**
 * Distance along the ray to where it enters the ramp: its box's slabs plus the
 * half-space below the slope (mirror of `ray_ramp`, plan ramps D7); 0 from inside.
 */
export function rayRamp(origin: Vec3, dir: Vec3, r: Ramp): number | null {
  const range = slabs(origin, dir, r);
  if (!range) return null;
  let [lo, hi] = range;
  const plane = (p: Vec3) => r.min[1] + (r.max[1] - r.min[1]) * rampFraction(r, p[0], p[2]);
  const g0 = origin[1] - plane(origin);
  const ahead: Vec3 = [origin[0] + dir[0], origin[1] + dir[1], origin[2] + dir[2]];
  const k = ahead[1] - plane(ahead) - g0;
  if (Math.abs(k) < 1e-9) {
    if (g0 > 0) return null;
  } else if (k > 0) {
    hi = Math.min(hi, -g0 / k);
  } else {
    lo = Math.max(lo, -g0 / k);
  }
  return lo <= hi ? lo : null;
}

/**
 * How far an own tracer flies: to the first box, ramp or the floor (y = 0), or
 * `MAX_SHOT_RANGE` over the walls (plan D5). `origin` is where the tracer is
 * drawn from — the muzzle since #26. A muzzle already
 * inside a box (gun pushed into a wall) gives 0: no tracer, accepted as cosmetic.
 */
export function ownTracerLength(origin: Vec3, dir: Vec3, boxes: readonly Aabb[], ramps: readonly Ramp[] = []): number {
  let nearest: number | null = null;
  const take = (d: number | null) => {
    if (d !== null && (nearest === null || d < nearest)) nearest = d;
  };
  for (const b of boxes) take(rayBox(origin, dir, b));
  for (const r of ramps) take(rayRamp(origin, dir, r));
  if (dir[1] < 0) {
    const floor = origin[1] / -dir[1];
    if (nearest === null || floor < nearest) nearest = floor;
  }
  return nearest ?? MAX_SHOT_RANGE;
}

/** How far up the slope (x, z) is: 0 at the low end, 1 at the high end, unclamped (mirror of `Ramp::slope_fraction`). */
export function rampFraction(r: Ramp, x: number, z: number): number {
  const axis = r.rise === "pos_x" || r.rise === "neg_x" ? 0 : 2;
  const v = axis === 0 ? x : z;
  const len = r.max[axis] - r.min[axis];
  return r.rise === "pos_x" || r.rise === "pos_z" ? (v - r.min[axis]) / len : (r.max[axis] - v) / len;
}

/** The ramp's surface height at (x, z), clamped to its length (mirror of `Ramp::surface`). */
export function rampSurface(r: Ramp, x: number, z: number): number {
  const t = Math.min(1, Math.max(0, rampFraction(r, x, z)));
  return r.min[1] + (r.max[1] - r.min[1]) * t;
}

// ---- the surface a shot ended on (client-only, no server counterpart; plan bullet-effects D5) ----

/** What an arena shot ended on and which way that surface faces (unit normal). */
export interface Surface {
  kind: "floor" | "box" | "ramp";
  normal: Vec3;
}

/** How close to the shot's end a surface must be to be the one it hit, m. */
const ON_SURFACE = 0.02;

/** Where the ray enters `b` (from 0) and the face it enters through, or null. */
function boxEntry(origin: Vec3, dir: Vec3, b: Aabb): { t: number; normal: Vec3 } | null {
  const range = slabs(origin, dir, b);
  if (!range) return null;
  const t = range[0];
  let axis = -1;
  let best = -Infinity;
  for (let i = 0; i < 3; i++) {
    if (Math.abs(dir[i]) < 1e-9) continue;
    const enter = Math.min((b.min[i] - origin[i]) / dir[i], (b.max[i] - origin[i]) / dir[i]);
    if (enter > best) [best, axis] = [enter, i];
  }
  const normal: Vec3 = [0, 0, 0];
  if (axis >= 0) normal[axis] = -Math.sign(dir[axis]);
  return { t, normal };
}

/** A ramp's slope normal: up, leaning away from the side it rises towards. */
function slopeNormal(r: Ramp): Vec3 {
  const axis = r.rise === "pos_x" || r.rise === "neg_x" ? 0 : 2;
  const lean = (r.max[1] - r.min[1]) / (r.max[axis] - r.min[axis]);
  const n: Vec3 = [0, 1, 0];
  n[axis] = r.rise === "pos_x" || r.rise === "pos_z" ? -lean : lean;
  const len = Math.hypot(n[0], n[1], n[2]);
  return [n[0] / len, n[1] / len, n[2] / len];
}

/** Where the ray enters the ramp and through what: its slope or one of its box's faces (as `rayRamp`). */
function rampEntry(origin: Vec3, dir: Vec3, r: Ramp): { t: number; normal: Vec3 } | null {
  const t = rayRamp(origin, dir, r);
  if (t === null) return null;
  const face = boxEntry(origin, dir, r);
  // Entered through a box face unless the slope cut in later than the box's own entry.
  if (face && Math.abs(face.t - t) < 1e-6) return { t, normal: face.normal };
  return { t, normal: slopeNormal(r) };
}

/**
 * The surface a shot from `origin` along `dir` that ended at `length` hit: the
 * floor (y = 0), a box or a ramp within 2 cm of its end, the nearest; null if
 * none is there (a shot at full range, or over the walls).
 */
export function surfaceAt(origin: Vec3, dir: Vec3, length: number, boxes: readonly Aabb[], ramps: readonly Ramp[]): Surface | null {
  let found: (Surface & { gap: number }) | null = null;
  const consider = (kind: Surface["kind"], t: number | null, normal: Vec3) => {
    if (t === null) return;
    const gap = Math.abs(t - length);
    if (gap <= ON_SURFACE && (found === null || gap < found.gap)) found = { kind, normal, gap };
  };
  if (dir[1] < 0) consider("floor", origin[1] / -dir[1], [0, 1, 0]);
  for (const b of boxes) {
    const e = boxEntry(origin, dir, b);
    if (e) consider("box", e.t, e.normal);
  }
  for (const r of ramps) {
    const e = rampEntry(origin, dir, r);
    if (e) consider("ramp", e.t, e.normal);
  }
  if (found === null) return null;
  const { kind, normal } = found as Surface & { gap: number };
  return { kind, normal: normal.map((v) => v + 0) as Vec3 };
}
