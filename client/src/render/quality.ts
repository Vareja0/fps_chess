// Render resolution for the screen (plan render-performance D3): the toon
// outline already draws the scene twice per frame, so pixels beyond a 2x
// ratio cost far more than they show, and MSAA adds little on a dense screen.
// Pure.

/** The highest pixel ratio the scene renders at. */
export const MAX_PIXEL_RATIO = 2;

/** The renderer's pixel ratio and antialiasing for a screen of `dpr` device pixels per CSS pixel. */
export function renderQuality(dpr: number): { pixelRatio: number; antialias: boolean } {
  return { pixelRatio: Math.min(dpr, MAX_PIXEL_RATIO), antialias: dpr < MAX_PIXEL_RATIO };
}
