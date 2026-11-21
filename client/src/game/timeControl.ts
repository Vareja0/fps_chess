/**
 * **Time control**: a match's clock rule, `minutes+increment` (plan time-controls D1–D4).
 * Mirror of `shared/src/time_control.rs` (D15): change both together.
 */

export type Category = "Bullet" | "Blitz" | "Rapid";

export interface TimeControl {
  /** `"3+2"`: what `join` sends and history stores. */
  id: string;
  minutes: number;
  /** Seconds added per accepted move. */
  increment: number;
  category: Category;
}

const preset = (minutes: number, increment: number, category: Category): TimeControl => ({
  id: `${minutes}+${increment}`,
  minutes,
  increment,
  category,
});

/** Every time control there is, in menu order (D1, D2). */
export const TIME_CONTROLS: readonly TimeControl[] = [
  preset(1, 0, "Bullet"),
  preset(2, 1, "Bullet"),
  preset(3, 0, "Blitz"),
  preset(3, 2, "Blitz"),
  preset(5, 0, "Blitz"),
  preset(10, 0, "Rapid"),
  preset(15, 10, "Rapid"),
];

/** 10+0, the clock before time controls existed (D3). */
export const DEFAULT_TIME_CONTROL = "10+0";

const byId = (id: string | null): TimeControl | undefined => TIME_CONTROLS.find((t) => t.id === id);

/** The remembered choice if it is still a preset, else the default (D11). */
export function storedTimeControl(raw: string | null): string {
  return byId(raw)?.id ?? DEFAULT_TIME_CONTROL;
}

/** `"3 + 2"`: a chip's text. */
export function chipText(tc: TimeControl): string {
  return `${tc.minutes} + ${tc.increment}`;
}

/** `"Blitz 3 + 2"`; an id that is no preset is shown as is (D4, D14). */
export function timeControlLabel(id: string): string {
  const tc = byId(id);
  return tc ? `${tc.category} ${chipText(tc)}` : id;
}
