import { describe, expect, it } from "vitest";
import { ARENA_HALF_SIZE, step } from "./movement";
import type { InputFrame } from "../net/protocol";

const input = (move_x: number, move_z: number, yaw: number): InputFrame => ({
  seq: 0,
  move_x,
  move_z,
  yaw,
  pitch: 0,
  fire: false,
  reload: false,
});

describe("step", () => {
  it("keeps players inside the arena", () => {
    expect(step([29.9, 0, 0], input(1, 0, 0), 1)[0]).toBe(ARENA_HALF_SIZE);
    expect(step([0, 0, -29.9], input(0, 1, 0), 1)[2]).toBe(-ARENA_HALF_SIZE);
  });

  it("moves forward down -z at yaw 0", () => {
    const p = step([0, 0, 0], input(0, 1, 0), 0.5);
    expect(p[2]).toBeCloseTo(-4);
  });
});
