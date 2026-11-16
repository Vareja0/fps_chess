// Client-side arena maths for own tracers (plan: docs/plans/arena.md, D5):
// where a shot would meet the walls and cover, ignoring the enemy — the
// server decides hits. Mirror of `ray_box` and `obstacle_distance` in
// `server/src/game/duel/combat.rs`. Pure.
import type { Aabb, Vec3 } from "../net/protocol";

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
