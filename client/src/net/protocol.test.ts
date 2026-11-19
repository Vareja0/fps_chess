import { expect, test } from "vitest";
import { TICK_RATE_HZ, ticks, ticksAt } from "./protocol";

test("K1: ticks round a duration to the nearest tick at any rate (mirror of shared::ticks_at)", () => {
  const table: [number, number, number][] = [
    [400, 12, 24],
    [133, 4, 8],
    [267, 8, 16],
    [1067, 32, 64],
    [2133, 64, 128],
    [10_000, 300, 600],
    [0, 0, 0],
  ];
  for (const [ms, at30, at60] of table) {
    expect(ticksAt(ms, 30)).toBe(at30);
    expect(ticksAt(ms, 60)).toBe(at60);
  }
  expect(ticks(1000)).toBe(TICK_RATE_HZ);
});

test("K3: the client ticks at 60 Hz, like the server", () => {
  expect(TICK_RATE_HZ).toBe(60);
});
