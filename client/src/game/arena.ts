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
