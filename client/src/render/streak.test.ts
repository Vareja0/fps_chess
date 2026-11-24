import { describe, expect, test } from "vitest";
import { arrivalMs, casingAt, streakAt, TRACER_SPEED } from "./streak";

const near = (got: { tail: number; head: number } | null, want: [number, number]) => {
  expect(got).not.toBeNull();
  expect(got!.tail).toBeCloseTo(want[0], 6);
  expect(got!.head).toBeCloseTo(want[1], 6);
};

describe("tracer motion (plan bullet-effects D1, D3)", () => {
  test("S1: the head flies at 200 m/s, the tail follows L behind, gone once the tail reaches the end", () => {
    expect(TRACER_SPEED).toBe(200);
    near(streakAt(0, 50, 2), [0, 0]);
    near(streakAt(0.005, 50, 2), [0, 1]);
    near(streakAt(0.1, 50, 2), [18, 20]);
    near(streakAt(0.25, 50, 2), [48, 50]);
    expect(streakAt(0.26, 50, 2)).toBeNull();
  });

  test("S1: a shot shorter than the tracer, and one of length 0", () => {
    near(streakAt(0.001, 0.5, 2), [0, 0.2]);
    near(streakAt(0.003, 0.5, 2), [0, 0.5]);
    expect(streakAt(0.013, 0.5, 2)).toBeNull();
    expect(streakAt(0, 0, 2)).toBeNull();
    expect(streakAt(1, 0, 2)).toBeNull();
  });

  test("S2: the impact arrives with the head", () => {
    expect(arrivalMs(50)).toBe(250);
    expect(arrivalMs(0)).toBe(0);
  });
});

describe("a casing's path (plan bullet-effects D9, N3)", () => {
  const from: [number, number, number] = [0, 1.5, 0];
  const vel: [number, number, number] = [2, 1.5, 0];

  test("S3: it rises, falls, bounces once off the floor, then lies still; never below the floor", () => {
    const ys = Array.from({ length: 301 }, (_, i) => casingAt(i / 200, from, vel)[1]);
    expect(Math.min(...ys)).toBeGreaterThanOrEqual(0);
    expect(ys[10]).toBeGreaterThan(from[1]); // rising at first
    // First contact at t1 (from y 1.5 thrown up at 1.5 m/s), then up again, then down for good by ~1.19 s.
    const t1 = (vel[1] + Math.sqrt(vel[1] ** 2 + 2 * 9.8 * from[1])) / 9.8;
    expect(casingAt(t1, from, vel)[1]).toBeCloseTo(0, 9);
    const bounced = casingAt(t1 + 0.1, from, vel)[1];
    expect(bounced).toBeGreaterThan(0);
    expect(bounced).toBeLessThan(from[1]);
    expect(casingAt(1.3, from, vel)[1]).toBe(0);
    // Lying still: the position stops changing.
    expect(casingAt(1.4, from, vel)).toEqual(casingAt(1.5, from, vel));
  });

  test("S3: the bounce keeps 0.6 of the horizontal speed", () => {
    // Without the bounce the casing would carry on at 2 m/s; after it, it moves at 1.2 m/s until it settles.
    const tHit = (vel[1] + Math.sqrt(vel[1] ** 2 + 2 * 9.8 * from[1])) / 9.8;
    const x1 = casingAt(tHit + 0.01, from, vel)[0];
    const x2 = casingAt(tHit + 0.02, from, vel)[0];
    expect((x2 - x1) / 0.01).toBeCloseTo(1.2, 3);
  });
});
