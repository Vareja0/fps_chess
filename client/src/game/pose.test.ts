// Mirror of shared::pose's dequantizing (plan hitbox-pose D7): the same literals
// are asserted in shared/src/pose.rs p5.
import { describe, expect, test } from "vitest";
import { bodyPose } from "./pose";

describe("bodyPose (plan hitbox-pose D7)", () => {
  test("C1: the quantized extremes and rest", () => {
    const p = bodyPose({ hop: 255, forward: 127, right: -127, squash: 127 });
    // The encoding's ranges (plan duel-board-animations D3): 0.2 m of hop, +-15 degrees of lean.
    expect(p.offsetY).toBeCloseTo(0.2, 6);
    expect(p.forward).toBeCloseTo((15 * Math.PI) / 180, 6);
    expect(p.right).toBeCloseTo((-15 * Math.PI) / 180, 6);
    expect(p.scaleY).toBeCloseTo(1.12, 6);
    expect(p.scaleXZ).toBeCloseTo(1 / Math.sqrt(1.12), 6);
    expect(bodyPose({ hop: 0, forward: 0, right: 0, squash: 0 })).toEqual({
      offsetY: 0,
      forward: 0,
      right: 0,
      scaleY: 1,
      scaleXZ: 1,
    });
  });

  test("C1b: interpolated (fractional) values scale linearly", () => {
    const p = bodyPose({ hop: 127.5, forward: 63.5, right: 0, squash: -63.5 });
    expect(p.offsetY).toBeCloseTo(0.1, 6);
    expect(p.forward).toBeCloseTo((7.5 * Math.PI) / 180, 6);
    expect(p.scaleY).toBeCloseTo(0.94, 6);
  });
});
