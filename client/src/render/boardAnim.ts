// The board's piece animations (plan duel-board-animations D10), by elapsed time so they play the same at any frame
// rate: a move's lift and landing, a checked king's rock, a toppling piece. Pure.
import { SQUARE_SIZE } from "../net/protocol";

/** How high a moved piece lifts mid-slide, in squares (a knight jumps). */
const LIFT = 0.3;
const KNIGHT_LIFT = 0.8;
/** The landing squash: how much, and how long it springs back, ms. */
const LAND_SQUASH = 0.15;
export const LAND_MS = 60;
/** The checked king's rock: amplitude, rad, and rate, Hz. */
const ROCK = (8 * Math.PI) / 180;
const ROCK_HZ = 1.5;

const clamp01 = (v: number) => Math.min(1, Math.max(0, v));

/** A moved piece's height `t` (0..1) through its slide. */
export function liftArc(t: number, knight: boolean): number {
  return (knight ? KNIGHT_LIFT : LIFT) * SQUARE_SIZE * Math.sin(Math.PI * clamp01(t)) + 0;
}

/** A landed piece's height scale `ms` after landing. */
export function landSquash(ms: number): number {
  return 1 - LAND_SQUASH * (1 - clamp01(ms / LAND_MS));
}

/** A checked king's tilt `ms` into its check, rad. */
export function checkRock(ms: number): number {
  return ROCK * Math.sin(2 * Math.PI * ROCK_HZ * (ms / 1000)) + 0;
}

/** A piece falling over in `durationMs`: its tilt `ms` in, rad (0 upright .. PI/2 lying), speeding up like a fall. */
export function topple(ms: number, durationMs: number): number {
  const t = clamp01(ms / durationMs);
  return (Math.PI / 2) * t * t;
}
