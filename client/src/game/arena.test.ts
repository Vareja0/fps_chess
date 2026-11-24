import { describe, expect, test } from "vitest";
import type { Aabb, Ramp } from "../net/protocol";
import { MAX_SHOT_RANGE, ownTracerLength, rampSurface, rayBox, rayRamp, surfaceAt } from "./arena";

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

describe("ramp surface (plan ramps A1, mirror of Ramp::surface)", () => {
  const R: Ramp = { min: [-1, 0, -2], max: [1, 0.9, 2], rise: "neg_z" };
  test("rises linearly from the low end, clamped", () => {
    expect(rampSurface(R, 0, 2)).toBeCloseTo(0, 6);
    expect(rampSurface(R, 0, -2)).toBeCloseTo(0.9, 6);
    expect(rampSurface(R, 0, 0)).toBeCloseTo(0.45, 6);
    expect(rampSurface(R, 0, 9)).toBeCloseTo(0, 6);
    expect(rampSurface(R, 0, -9)).toBeCloseTo(0.9, 6);
    expect(rampSurface({ min: [0, 0, 0], max: [4, 1, 2], rise: "pos_x" }, 1, 1)).toBeCloseTo(0.25, 6);
  });
});

describe("shots against ramps (plan ramps H1, H3)", () => {
  const R: Ramp = { min: [-1, 0, -2], max: [1, 0.9, 2], rise: "neg_z" };
  test("H1: a ray enters a ramp at its slope or its faces", () => {
    expect(rayRamp([0, 0.3, 5], [0, 0, -1], R)).toBeCloseTo(5 - 2 / 3, 3);
    expect(rayRamp([0, 1, 5], [0, 0, -1], R)).toBeNull();
    expect(rayRamp([0, 0.1, 0], [0, 0, -1], R)).toBe(0);
    expect(rayRamp([0, 0.5, -5], [0, 0, 1], R)).toBeCloseTo(3, 3);
    expect(rayRamp([0, 2, 0], [0, -1, 0], R)).toBeCloseTo(1.55, 3);
    expect(rayRamp([3, 0.3, 5], [0, 0, -1], R)).toBeNull();
  });

  test("H3: an own tracer stops at a ramp", () => {
    expect(ownTracerLength([0, 0.3, 5], [0, 0, -1], [], [R])).toBeCloseTo(5 - 2 / 3, 3);
    expect(ownTracerLength([0, 1, 5], [0, 0, -1], [], [R])).toBe(MAX_SHOT_RANGE);
  });
});

describe("surfaceAt: what an arena shot ended on (plan bullet-effects D5)", () => {
  const box: Aabb = { min: [2, 0, -1], max: [3, 2, 1] };
  const ramp: Ramp = { min: [-1, 0, 5], max: [1, 0.9, 9], rise: "neg_z" }; // high end at z 5
  const close = (got: number[], want: number[]) => want.forEach((w, i) => expect(got[i]).toBeCloseTo(w, 6));

  test("A1: straight down onto the floor", () => {
    expect(surfaceAt([0, 1.7, 0], [0, -1, 0], 1.7, [box], [ramp])).toEqual({ kind: "floor", normal: [0, 1, 0] });
  });

  test("A2: into a box's side, and onto its top", () => {
    const side = surfaceAt([0, 1, 0], [1, 0, 0], 2, [box], [])!;
    expect(side.kind).toBe("box");
    close(side.normal, [-1, 0, 0]);
    const top = surfaceAt([2.5, 5, 0], [0, -1, 0], 3, [box], [])!;
    expect(top.kind).toBe("box");
    close(top.normal, [0, 1, 0]);
  });

  test("A3: onto a ramp's slope from above, and into its high side face", () => {
    // Straight down at z 7: the slope there is 0.9 · (9 − 7) / 4 = 0.45 high.
    const slope = surfaceAt([0, 3, 7], [0, -1, 0], 3 - 0.45, [], [ramp])!;
    expect(slope.kind).toBe("ramp");
    const n = Math.hypot(0.9, 4);
    close(slope.normal, [0, 4 / n, 0.9 / n]); // rising towards −z, it faces up and towards +z
    // Along +z into the high end's face at z 5, 0.5 m up.
    const face = surfaceAt([0, 0.5, 0], [0, 0, 1], 5, [], [ramp])!;
    expect(face.kind).toBe("ramp");
    close(face.normal, [0, 0, -1]);
  });

  test("A4: a shot that ended in the air touches nothing", () => {
    expect(surfaceAt([0, 1.7, 0], [0, 0, 1], 100, [box], [ramp])).toBeNull();
  });
});
