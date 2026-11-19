// Fixed-step accumulator for the client's input tick (`TICK_RATE_HZ`), and how far the
// next tick is along (for smoothing). Pure.
import { TICK_DT } from "../net/protocol";

/** Longest frame gap that still counts (s): a stalled tab does not catch up for minutes. */
const MAX_FRAME_S = 0.25;

/**
 * Add a frame's `elapsedMs` to the accumulator `acc` (seconds): how many
 * whole ticks to run now, what is left, and how far into the next tick the
 * leftover is (`alpha`, 0..1).
 */
export function advance(acc: number, elapsedMs: number): { ticks: number; acc: number; alpha: number } {
  let left = acc + Math.min(MAX_FRAME_S, Math.max(0, elapsedMs / 1000));
  let ticks = 0;
  while (left >= TICK_DT) {
    left -= TICK_DT;
    ticks++;
  }
  return { ticks, acc: left, alpha: Math.min(1, left / TICK_DT) };
}
