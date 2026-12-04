// The end-to-end smoke test's read-only hook (plan e2e-smoke D1): with `?e2e`
// in the URL the page exposes `window.fpsE2E` (square positions on screen,
// the player's side, WebGL); it sends and changes nothing.

/** `window.fpsE2E`: every member only reads. Shared with the Playwright spec so the two cannot drift. */
export interface FpsE2EHook {
  /** The browser can make a WebGL 2 context. */
  webgl(): boolean;
  /** Where to click to pick `square`, in page pixels; null if no point of it is visible. */
  squarePoint(square: { file: number; rank: number }): { x: number; y: number } | null;
  /** The player's side once paired. */
  side(): "white" | "black" | null;
  /** In a duel's first person. */
  inDuel(): boolean;
}

/** The page was opened for the end-to-end test. */
export function e2eEnabled(search: string): boolean {
  return new URLSearchParams(search).has("e2e");
}
