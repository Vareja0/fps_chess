// The master volume curve (plan game-audio D4).

/** The master gain for the Settings volume (0..100): squared, so the lower half of the slider is still audible. */
export function masterGain(volume: number): number {
  const v = Math.min(100, Math.max(0, volume)) / 100;
  return v * v;
}
