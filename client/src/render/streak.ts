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
