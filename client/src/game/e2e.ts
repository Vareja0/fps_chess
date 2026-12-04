// The end-to-end smoke test's read-only hook (plan e2e-smoke D1): with `?e2e`
// in the URL the page exposes `window.fpsE2E` (square positions on screen,
// the player's side, WebGL); it sends and changes nothing.

/** The page was opened for the end-to-end test. */
export function e2eEnabled(search: string): boolean {
  return new URLSearchParams(search).has("e2e");
}
