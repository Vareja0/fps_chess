// Shot effect motion, pure (plan bullet-effects D1, D3, D9): where a
// travelling tracer is along its shot, when its impact arrives, and the
// path of an ejected casing.

/** How fast a tracer's head flies, m/s (D1). */
export const TRACER_SPEED = 200;

/**
 * Where a tracer of length `tracerLength` is along a shot of `length`, `t`
 * seconds after it started: its tail and head as distances from the origin;
 * null once the tail has reached the end (gone), and always for a shot of
 * length ≤ 0 (D1).
 */
export function streakAt(t: number, length: number, tracerLength: number): { tail: number; head: number } | null {
  if (length <= 0) return null;
  const run = TRACER_SPEED * Math.max(0, t);
  const tail = Math.min(length, Math.max(0, run - tracerLength));
  if (tail >= length) return null;
  return { tail, head: Math.min(length, run) };
}

/** When a shot of `length` is reached by its tracer's head, ms after it started (D3). */
export function arrivalMs(length: number): number {
  return (1000 * Math.max(0, length)) / TRACER_SPEED;
}

const GRAVITY = 9.8;
/** On the floor bounce the casing keeps this much of its vertical and horizontal speed (D9). */
const BOUNCE_UP = 0.4;
const BOUNCE_ALONG = 0.6;

/**
 * Where a casing thrown from `from` at `vel` (m/s) is after `t` s: falling with
 * gravity, bouncing once off the floor (y = 0), then lying still where it
 * lands the second time (no wall collision; D9, N3).
 */
export function casingAt(t: number, from: readonly [number, number, number], vel: readonly [number, number, number]): [number, number, number] {
  const fly = (p: readonly number[], v: readonly number[], s: number): [number, number, number] => [
    p[0] + v[0] * s,
    Math.max(0, p[1] + v[1] * s - 0.5 * GRAVITY * s * s),
    p[2] + v[2] * s,
  ];
  const t1 = (vel[1] + Math.sqrt(vel[1] * vel[1] + 2 * GRAVITY * Math.max(0, from[1]))) / GRAVITY;
  if (t <= t1) return fly(from, vel, Math.max(0, t));
  const p1 = fly(from, vel, t1);
  const v1: [number, number, number] = [vel[0] * BOUNCE_ALONG, (GRAVITY * t1 - vel[1]) * BOUNCE_UP, vel[2] * BOUNCE_ALONG];
  const t2 = t1 + (2 * v1[1]) / GRAVITY;
  const s = Math.min(t, t2) - t1;
  const p = fly(p1, v1, s);
  return t >= t2 ? [p[0], 0, p[2]] : p;
}
