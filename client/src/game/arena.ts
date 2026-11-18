// Client-side arena maths for own tracers (plan: docs/plans/arena.md, D5):
// where a shot would meet the walls and cover, ignoring the enemy — the
// server decides hits. Mirror of `ray_box` and `obstacle_distance` in
// `server/src/game/duel/combat.rs`. Pure.
import type { Aabb, Ramp, Vec3 } from "../net/protocol";

/** A shot that meets nothing flies this far (mirror of `MAX_SHOT_RANGE`). */
export const MAX_SHOT_RANGE = 100;

/**
 * Distance along the ray from `origin` (direction `dir`) to where it enters
 * `b`, or null if it misses (the slab test, as on the server).
 */
export function rayBox(origin: Vec3, dir: Vec3, b: Aabb): number | null {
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
  return lo <= hi ? lo : null;
}

/**
 * How far an own tracer flies: to the first box or the floor (y = 0), or
 * `MAX_SHOT_RANGE` over the walls (plan D5). `origin` is where the tracer is
 * drawn from — the muzzle since #26. A muzzle already
 * inside a box (gun pushed into a wall) gives 0: no tracer, accepted as cosmetic.
 */
export function ownTracerLength(origin: Vec3, dir: Vec3, boxes: readonly Aabb[]): number {
  let nearest: number | null = null;
  for (const b of boxes) {
    const d = rayBox(origin, dir, b);
    if (d !== null && (nearest === null || d < nearest)) nearest = d;
  }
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
