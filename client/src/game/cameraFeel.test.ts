import { describe, expect, test } from "vitest";
import { CameraFeel } from "./cameraFeel";
import { readyAbility, type MotionState } from "./movement";

const DEG = Math.PI / 180;
const at60 = 1000 / 60;
const state = (vel: [number, number, number], onGround = true): MotionState => ({ pos: [0, 0, 0], vel, onGround, ability: readyAbility() });

describe("CameraFeel", () => {
  test("standing still: no offset, roll or FOV change", () => {
    const f = new CameraFeel();
    for (let i = 0; i < 30; i++) expect(f.update(state([0, 0, 0]), 0, at60)).toEqual({ offsetY: 0, roll: 0, fovDelta: 0 });
  });

  test("walking at full speed bobs within 4 cm, both ways", () => {
    const f = new CameraFeel();
    const ys: number[] = [];
    for (let i = 0; i < 60; i++) ys.push(f.update(state([0, 0, -8]), 0, at60).offsetY);
    expect(Math.max(...ys.map(Math.abs))).toBeLessThanOrEqual(0.04 + 1e-9);
    expect(Math.max(...ys)).toBeGreaterThan(0.02);
    expect(Math.min(...ys)).toBeLessThan(-0.02);
  });

  test("no bob in the air", () => {
    const f = new CameraFeel();
    for (let i = 0; i < 30; i++) expect(f.update(state([0, 3, -8], false), 0, at60).offsetY).toBe(0);
  });

  test("strafing right rolls the camera towards -2°, at any frame rate", () => {
    const at = (fps: number, frames: number) => {
      const f = new CameraFeel();
      let roll = 0;
      for (let i = 0; i < frames; i++) roll = f.update(state([8, 0, 0]), 0, 1000 / fps).roll;
      return roll;
    };
    expect(at(60, 30)).toBeCloseTo(-2 * DEG, 3);
    expect(Math.abs(at(60, 30) + 2 * DEG)).toBeLessThan(0.1 * DEG);
    expect(Math.abs(at(144, 72) + 2 * DEG)).toBeLessThan(0.1 * DEG);
  });

  test("full speed widens the view by up to 3°", () => {
    const f = new CameraFeel();
    let fov = 0;
    for (let i = 0; i < 60; i++) fov = f.update(state([0, 0, -8]), 0, at60).fovDelta;
    expect(fov).toBeCloseTo(3, 1);
  });

  test("landing dips the view by fall speed, recovering in 150 ms", () => {
    const f = new CameraFeel();
    f.update(state([0, -6.5, 0], false), 0, at60);
    expect(f.update(state([0, 0, 0]), 0, at60).offsetY).toBeCloseTo(-0.052, 6);
    let y = 0;
    for (let t = 0; t < 150; t += 10) y = f.update(state([0, 0, 0]), 0, 10).offsetY;
    expect(y).toBeCloseTo(0, 6);
  });

  test("a new landing during a dip restarts it from the new fall speed", () => {
    const f = new CameraFeel();
    f.update(state([0, -6.5, 0], false), 0, at60);
    f.update(state([0, 0, 0]), 0, at60);
    f.update(state([0, 0, 0]), 0, 50); // part-way through recovering
    f.update(state([0, -3, 0], false), 0, at60);
    expect(f.update(state([0, 0, 0]), 0, at60).offsetY).toBeCloseTo(-0.024, 6);
  });

  test("a hard landing dips at most 8 cm", () => {
    const f = new CameraFeel();
    f.update(state([0, -30, 0], false), 0, at60);
    expect(f.update(state([0, 0, 0]), 0, at60).offsetY).toBeCloseTo(-0.08, 6);
  });

  test("reset clears everything", () => {
    const f = new CameraFeel();
    for (let i = 0; i < 20; i++) f.update(state([8, 0, 0]), 0, at60);
    f.reset();
    expect(f.update(state([0, 0, 0]), 0, at60)).toEqual({ offsetY: 0, roll: 0, fovDelta: 0 });
  });
});
