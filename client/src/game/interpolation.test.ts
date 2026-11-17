import { describe, expect, test } from "vitest";
import type { EntityState } from "../net/protocol";
import { Interpolator } from "./interpolation";

const entity = (id: number, x: number): EntityState => ({
  id,
  kind: { type: "player", name: "n", health: 100, ammo: 8, reloading: false },
  pos: [x, 0, 0],
  vel: [0, 0, 0],
  on_ground: true,
  ability: { cooldown: 0, active: 0, dir: [0, 0], air_jump_used: false, held: false },
  yaw: 0,
});

describe("Interpolator view tick", () => {
  test("between two snapshots: the floor of the lerped tick", () => {
    const i = new Interpolator();
    i.push([entity(1, 0)], 10, 1000);
    i.push([entity(1, 3)], 13, 1100);
    // Render time is 100 ms back (INTERP_DELAY_MS): t = 1050, halfway.
    const s = i.sample(1150);
    expect(s.entities).toHaveLength(1);
    expect(s.entities[0].pos[0]).toBeCloseTo(1.5, 5);
    expect(s.tick).toBe(11); // floor(10 + 0.5 * 3)
  });

  test("at or after the newest arrival: the newest tick", () => {
    const i = new Interpolator();
    i.push([entity(1, 0)], 10, 1000);
    i.push([entity(1, 3)], 13, 1100);
    expect(i.sample(1300).tick).toBe(13); // t = 1200 > 1100
    expect(i.sample(1200).tick).toBe(13); // t = 1100, exactly at b
  });

  test("earlier than the first arrival: the first tick", () => {
    const i = new Interpolator();
    i.push([entity(1, 0)], 10, 1000);
    i.push([entity(1, 3)], 13, 1100);
    expect(i.sample(1000).tick).toBe(10); // t = 900 < 1000
  });

  test("one snapshot: its tick", () => {
    const i = new Interpolator();
    i.push([entity(1, 0)], 7, 1000);
    expect(i.sample(2000).tick).toBe(7);
  });

  test("empty buffer: no entities, tick 0", () => {
    const i = new Interpolator();
    expect(i.sample(1000)).toEqual({ entities: [], tick: 0 });
  });
});
