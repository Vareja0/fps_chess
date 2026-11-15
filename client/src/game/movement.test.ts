// Mirror of the Rust movement tests (shared/src/movement.rs): same cases,
// same numbers (plan: docs/plans/movement-feel.md, M1-M10).
import { describe, expect, test } from "vitest";
import type { InputFrame } from "../net/protocol";
import { ARENA_HALF_SIZE, atRest, GRAVITY, MAX_SPEED, step, type MotionState } from "./movement";

const DT = 1 / 30;

const input = (move_x: number, move_z: number, jump = false): InputFrame => ({
  seq: 0,
  move_x,
  move_z,
  yaw: 0,
  pitch: 0,
  fire: false,
  reload: false,
  jump,
});

const hspeed = (s: MotionState) => Math.hypot(s.vel[0], s.vel[2]);

describe("movement step", () => {
  test("speed builds up to the top over four ticks", () => {
    let s = atRest([0, 0, 0]);
    for (const expected of [2, 4, 6, 8, 8, 8]) {
      s = step(s, input(0, 1), DT);
      expect(hspeed(s)).toBeCloseTo(expected, 3);
    }
    expect(s.vel[2]).toBeLessThan(0);
  });

  test("friction stops a runner in five ticks", () => {
    let s: MotionState = { ...atRest([0, 0, 0]), vel: [0, 0, -8] };
    for (const expected of [6.333, 4.667, 3, 1.333, 0, 0]) {
      s = step(s, input(0, 0), DT);
      expect(hspeed(s)).toBeCloseTo(expected, 3);
    }
  });

  test("turning carries momentum", () => {
    const s = step({ ...atRest([0, 0, 0]), vel: [0, 0, -8] }, input(1, 0), DT);
    expect(-s.vel[2]).toBeCloseTo(6.586, 3);
    expect(s.vel[0]).toBeCloseTo(1.414, 3);
  });

  test("a jump rises about 95 cm and lands on tick 19", () => {
    let s = step(atRest([0, 0, 0]), input(0, 0, true), DT);
    expect(s.onGround).toBe(false);
    let apex = s.pos[1];
    let landed: number | null = null;
    for (let tick = 2; tick <= 40; tick++) {
      s = step(s, input(0, 0), DT);
      apex = Math.max(apex, s.pos[1]);
      if (s.onGround) {
        landed = tick;
        break;
      }
    }
    expect(landed).toBe(19);
    expect(apex).toBeCloseTo(0.95, 3);
    expect([s.pos[1], s.vel[1]]).toEqual([0, 0]);
  });

  test("jumping needs the ground at the start of the tick", () => {
    let s = step(atRest([0, 0, 0]), input(0, 0, true), DT);
    const vy = s.vel[1];
    s = step(s, input(0, 0, true), DT);
    expect(s.vel[1]).toBeCloseTo(vy - GRAVITY * DT, 5);
    for (let t = 3; t <= 18; t++) s = step(s, input(0, 0), DT);
    s = step(s, input(0, 0, true), DT);
    expect(s.onGround).toBe(true);
    s = step(s, input(0, 0, true), DT);
    expect(s.onGround).toBe(false);
  });

  test("control in the air is reduced", () => {
    let s: MotionState = { ...atRest([0, 5, 0]), onGround: false };
    for (let i = 0; i < 6; i++) s = step(s, input(0, 1), DT);
    expect(hspeed(s)).toBeCloseTo(3, 3);
  });

  test("there is no friction in the air", () => {
    const s: MotionState = { pos: [0, 5, 0], vel: [0, 0, -8], onGround: false };
    expect(hspeed(step(s, input(0, 0), DT))).toBeCloseTo(8, 3);
  });

  test("walls stop the velocity into them", () => {
    const s = step({ pos: [29.9, 0, 0], vel: [8, 0, 0], onGround: true }, input(1, 0), DT);
    expect(s.pos[0]).toBe(ARENA_HALF_SIZE);
    expect(s.vel[0]).toBe(0);
  });

  test("diagonal input is not faster", () => {
    let s = atRest([0, 0, 0]);
    for (let i = 0; i < 10; i++) s = step(s, input(1, 1), DT);
    expect(hspeed(s)).toBeCloseTo(MAX_SPEED, 4);
  });

  test("oversized input is clamped", () => {
    let s = atRest([0, 0, 0]);
    for (let i = 0; i < 10; i++) s = step(s, input(0, 50), DT);
    expect(hspeed(s)).toBeCloseTo(MAX_SPEED, 3);
  });

  test("hands back a new state, never the one passed in", () => {
    const s = atRest([0, 0, 0]);
    const next = step(s, input(0, 1), DT);
    expect(next).not.toBe(s);
    expect(s.vel).toEqual([0, 0, 0]);
  });
});
