import { describe, expect, test } from "vitest";
import { arrivalMs, streakAt, TRACER_SPEED } from "./streak";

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
