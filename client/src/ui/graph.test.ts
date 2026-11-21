import { describe, expect, test } from "vitest";
import type { HistoryEntry } from "../net/history";
import { graphLine, ratingPoints } from "./graph";

/** A match (newest first in a history list) rated `before` → `after`. */
function rated(before: number | null, after: number | null): HistoryEntry {
  return {
    id: "x",
    color: "white",
    opponent: { name: "trinity", account: true },
    result: "win",
    reason: "checkmate",
    rating_before: before,
    rating_after: after,
    started_at: "2026-11-21T14:00:00Z",
    finished_at: "2026-11-21T14:30:00Z",
    time_control: "10+0",
  };
}

describe("ratingPoints (plan player-hub P5)", () => {
  test("oldest first: the oldest match's rating before, then every rating after", () => {
    const newestFirst = [rated(1216, 1199), rated(1200, 1216)];
    expect(ratingPoints(newestFirst)).toEqual([1200, 1216, 1199]);
    expect(newestFirst[0].rating_after).toBe(1199);
    expect(newestFirst.map((e) => e.rating_before)).toEqual([1216, 1200]);
  });

  test("matches without ratings are skipped", () => {
    expect(ratingPoints([rated(1216, 1230), rated(null, null), rated(1200, 1216)])).toEqual([1200, 1216, 1230]);
    expect(ratingPoints([rated(null, null)])).toEqual([]);
    expect(ratingPoints([])).toEqual([]);
    expect(ratingPoints([rated(1200, 1184)])).toEqual([1200, 1184]);
  });
});

describe("graphLine (plan player-hub P5)", () => {
  test("x evenly spaced inside the padding, highest at the top, lowest at the bottom", () => {
    expect(graphLine([1200, 1216, 1199], 300, 120, 8)).toEqual([
      [8, 112 - (1 / 17) * 104],
      [150, 8],
      [292, 112],
    ]);
  });

  test("equal ratings run through the vertical centre", () => {
    expect(graphLine([1200, 1200, 1200], 300, 120, 8).map(([, y]) => y)).toEqual([60, 60, 60]);
  });

  test("two points span the width; 51 points are evenly spaced", () => {
    expect(graphLine([1200, 1216], 300, 120, 8).map(([x]) => x)).toEqual([8, 292]);
    const xs = graphLine(Array.from({ length: 51 }, (_, i) => 1200 + i), 300, 120, 8).map(([x]) => x);
    expect(xs[0]).toBe(8);
    expect(xs[50]).toBe(292);
    expect(xs[25]).toBeCloseTo(150);
  });
});
