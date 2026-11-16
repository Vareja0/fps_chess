import { describe, expect, test } from "vitest";
import type { Aabb } from "../net/protocol";
import { MAX_SHOT_RANGE, ownTracerLength, rayBox } from "./arena";

// Cases as H2/H3 in `server/src/game/duel/combat.rs`, without the target.
const blocker: Aabb = { min: [-1, 0, -1], max: [1, 3, 1] };
const eye: [number, number, number] = [0, 1.7, -20];

describe("rayBox (mirror of the server's ray_box)", () => {
  test("a ray enters a box at its near face", () => {
    expect(rayBox(eye, [0, 0, 1], blocker)).toBeCloseTo(19, 4);
  });

  test("a ray pointing away or running parallel beside the box misses", () => {
    expect(rayBox(eye, [0, 0, -1], blocker)).toBeNull();
    expect(rayBox(eye, [1, 0, 0], blocker)).toBeNull();
  });
});

describe("ownTracerLength", () => {
  test("a muzzle already inside cover gives no tracer (gun pushed into a wall)", () => {
    const wall: Aabb = { min: [-1, 0, 0], max: [1, 3, 1] };
    expect(ownTracerLength([0, 1.4, 0.5], [0, 0, 1], [wall])).toBe(0);
  });


  test("cover between the eye and the target ends the tracer at its face", () => {
    expect(ownTracerLength(eye, [0, 0, 1], [blocker])).toBeCloseTo(19, 4);
  });

  test("a clear horizontal shot flies to the max range", () => {
    expect(ownTracerLength(eye, [0, 0, 1], [])).toBe(MAX_SHOT_RANGE);
    expect(ownTracerLength(eye, [0, 0, 1], [blocker])).toBeLessThan(MAX_SHOT_RANGE);
  });

  test("a shot into the floor stops at the plane y = 0", () => {
    // 30° down from 1.7 m: 1.7 / sin(30°) = 3.4 m along the ray.
    const down: [number, number, number] = [0, -Math.sin(Math.PI / 6), Math.cos(Math.PI / 6)];
    expect(ownTracerLength(eye, down, [])).toBeCloseTo(3.4, 4);
  });

  test("the nearest of box and floor wins", () => {
    // The floor at 3.4 m beats a box 23 m along the same ray.
    const farBox: Aabb = { min: [-1, 0, 10], max: [1, 3, 12] };
    const down: [number, number, number] = [0, -Math.sin(Math.PI / 6), Math.cos(Math.PI / 6)];
    expect(ownTracerLength(eye, down, [farBox])).toBeCloseTo(3.4, 4);
    // And a box at 19 m beats "no floor" on a horizontal ray.
    expect(ownTracerLength(eye, [0, 0, 1], [blocker])).toBeCloseTo(19, 4);
  });
});
