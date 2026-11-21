// The rating graph's maths (plan player-hub D12): pure, so tested in node;
// `menu.ts` draws the SVG from it.
import type { HistoryEntry } from "../net/history";

/**
 * Ratings oldest first from newest-first history `entries` (not mutated):
 * the oldest rated match's rating before, then every rated match's rating
 * after. Matches without ratings are skipped (the server writes both or neither).
 */
export function ratingPoints(entries: readonly HistoryEntry[]): number[] {
  const rated = entries.filter((e) => e.rating_before !== null && e.rating_after !== null).reverse();
  if (rated.length === 0) return [];
  return [rated[0].rating_before as number, ...rated.map((e) => e.rating_after as number)];
}

/**
 * `[x, y]` per point in a `width` × `height` box inside `pad`: x evenly
 * spaced, the highest rating at the top, the lowest at the bottom; all equal
 * → the vertical centre. Needs at least 2 points.
 */
export function graphLine(points: readonly number[], width: number, height: number, pad: number): [number, number][] {
  const high = Math.max(...points);
  const low = Math.min(...points);
  const step = (width - 2 * pad) / (points.length - 1);
  return points.map((r, i) => {
    const y = high === low ? height / 2 : pad + ((high - r) / (high - low)) * (height - 2 * pad);
    return [pad + i * step, y];
  });
}
