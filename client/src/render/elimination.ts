// The **Elimination** and the **Duel outro** (plan duel-board-animations D5, D6): what the last 0.4 s in the arena
// look like after a duel ends, by elapsed time, so they play the same at any frame rate. Pure.

/** The outro's length in the arena, ms. */
export const OUTRO_MS = 400;
/** The board fading in after the outro, ms. */
export const FADE_IN_MS = 250;
/** The loser's piece falls over in this long, ms. */
const TOPPLE_MS = 300;
/** Then sinks this far, m, from SINK_FROM_MS to the outro's end. */
const SINK_M = 0.3;
const SINK_FROM_MS = 250;
/** The winner's hop when you lose: height, m, and length, ms. */
const HOP_M = 0.25;
const HOP_MS = 300;
/** Your own fall when you lose: roll, rad, and drop to the floor, m. */
const CAM_ROLL = 0.5;
const CAM_DROP = 1.3;
/** The screen fades to dark over the outro's last this long, ms. */
const FADE_MS = 250;

export interface OutroFrame {
  /** The opponent's piece tipped over, rad (0 upright, PI/2 lying). */
  topple: number;
  /** The opponent's piece sunk into the floor, m. */
  sink: number;
  /** The opponent's piece lifted (its victory hop), m. */
  hop: number;
  /** Your view's roll, rad, and how far it has dropped, m. */
  camRoll: number;
  camDrop: number;
  /** How dark the screen is, 0..1. */
  fade: number;
}

const clamp01 = (v: number) => Math.min(1, Math.max(0, v));

/** The outro `ms` after the duel ended; `won`: you won it (the opponent falls) or lost it (you fall). */
export function outroFrame(ms: number, won: boolean): OutroFrame {
  const t = Math.max(0, ms);
  const fall = clamp01(t / TOPPLE_MS);
  const fade = clamp01((t - (OUTRO_MS - FADE_MS)) / FADE_MS);
  if (won) {
    return {
      topple: (Math.PI / 2) * fall * fall, // gravity: slow, then fast
      sink: SINK_M * clamp01((t - SINK_FROM_MS) / (OUTRO_MS - SINK_FROM_MS)),
      hop: 0,
      camRoll: 0,
      camDrop: 0,
      fade,
    };
  }
  const own = clamp01(t / OUTRO_MS);
  return {
    topple: 0,
    sink: 0,
    hop: t < HOP_MS ? HOP_M * Math.sin((Math.PI * t) / HOP_MS) : 0,
    camRoll: CAM_ROLL * own * own,
    camDrop: CAM_DROP * own * own,
    fade,
  };
}

/** How dark the board still is `ms` into its fade-in after the outro, 1..0. */
export function fadeIn(ms: number): number {
  return 1 - clamp01(ms / FADE_IN_MS);
}

/** The **Duel intro** (plan duel-board-animations D7): the board camera's swoop, ms, and its closing fade, ms. */
export const INTRO_MS = 500;
const INTRO_FADE_MS = 200;

export interface IntroFrame {
  /** How far the board camera has swooped toward the capture, 0..1 (eased). */
  swoop: number;
  /** How dark the screen is, 0..1. */
  fade: number;
}

/** The intro `ms` after the duel started; then the arena fades in (`fadeIn`). */
export function introFrame(ms: number): IntroFrame {
  const t = clamp01(ms / INTRO_MS);
  return {
    swoop: t * t * (3 - 2 * t),
    fade: clamp01((ms - (INTRO_MS - INTRO_FADE_MS)) / INTRO_FADE_MS),
  };
}
