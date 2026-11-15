import { describe, expect, test } from "vitest";
import { clampPitch, LOOK_RAD_PER_PX, lookDelta } from "./look";

describe("lookDelta", () => {
  test("maps mouse movement to yaw and pitch at the base rate", () => {
    // 100 px × 0.0025 rad/px; yaw turns left (negative) for rightward movement.
    expect(lookDelta(1, false, 100, 0)).toEqual({ dyaw: -100 * LOOK_RAD_PER_PX, dpitch: 0 });
    expect(lookDelta(1, false, 0, 100)).toEqual({ dyaw: 0, dpitch: -100 * LOOK_RAD_PER_PX });
  });

  test("sensitivity scales both axes", () => {
    expect(lookDelta(2, false, 100, 100)).toEqual({
      dyaw: -200 * LOOK_RAD_PER_PX,
      dpitch: -200 * LOOK_RAD_PER_PX,
    });
  });

  test("invert Y flips only the pitch", () => {
    expect(lookDelta(1, true, 100, 100)).toEqual({
      dyaw: -100 * LOOK_RAD_PER_PX,
      dpitch: 100 * LOOK_RAD_PER_PX,
    });
  });
});

describe("clampPitch", () => {
  test("clamps just inside straight up or down", () => {
    const limit = Math.PI / 2 - 0.01;
    expect(clampPitch(10)).toBeCloseTo(limit, 10);
    expect(clampPitch(-10)).toBeCloseTo(-limit, 10);
    expect(clampPitch(0.5)).toBe(0.5);
  });
});
