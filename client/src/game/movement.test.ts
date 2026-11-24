// Mirror of the Rust movement tests (shared/src/movement.rs): same cases,
// same numbers (plan: docs/plans/movement-feel.md, M1-M10).
import { readdirSync, readFileSync } from "node:fs";
import { describe, expect, test } from "vitest";
import { TICK_DT, ticks, type InputFrame } from "../net/protocol";
import {
  abilityFromWire,
  atRest,
  BODY_HALF,
  BLINK_COOLDOWN,
  BODY_HEIGHT,
  CHARGE_COOLDOWN,
  CHARGE_TICKS,
  DASH_COOLDOWN,
  DASH_TICKS,
  GRAVITY,
  MAX_SPEED,
  readyAbility,
  step,
  traitCooldown,
  traitFor,
  type MotionState,
  type Trait,
} from "./movement";
import type { Aabb, Ramp, Vec3 } from "../net/protocol";
import { rampSurface } from "./arena";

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
  ability: false,
  view_tick: 0,
});

const hspeed = (s: MotionState) => Math.hypot(s.vel[0], s.vel[2]);

describe("movement step", () => {
  test("speed builds up to the top over four ticks", () => {
    let s = atRest([0, 0, 0]);
    for (const expected of [2, 4, 6, 8, 8, 8]) {
      s = step(s, input(0, 1), DT, []);
      expect(hspeed(s)).toBeCloseTo(expected, 3);
    }
    expect(s.vel[2]).toBeLessThan(0);
  });

  test("friction stops a runner in five ticks", () => {
    let s: MotionState = { ...atRest([0, 0, 0]), vel: [0, 0, -8] };
    for (const expected of [6.333, 4.667, 3, 1.333, 0, 0]) {
      s = step(s, input(0, 0), DT, []);
      expect(hspeed(s)).toBeCloseTo(expected, 3);
    }
  });

  test("turning carries momentum", () => {
    const s = step({ ...atRest([0, 0, 0]), vel: [0, 0, -8] }, input(1, 0), DT, []);
    expect(-s.vel[2]).toBeCloseTo(6.586, 3);
    expect(s.vel[0]).toBeCloseTo(1.414, 3);
  });

  test("a jump rises about 95 cm and lands on tick 19", () => {
    let s = step(atRest([0, 0, 0]), input(0, 0, true), DT, []);
    expect(s.onGround).toBe(false);
    let apex = s.pos[1];
    let landed: number | null = null;
    for (let tick = 2; tick <= 40; tick++) {
      s = step(s, input(0, 0), DT, []);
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
    let s = step(atRest([0, 0, 0]), input(0, 0, true), DT, []);
    const vy = s.vel[1];
    s = step(s, input(0, 0, true), DT, []);
    expect(s.vel[1]).toBeCloseTo(vy - GRAVITY * DT, 5);
    for (let t = 3; t <= 18; t++) s = step(s, input(0, 0), DT, []);
    s = step(s, input(0, 0, true), DT, []);
    expect(s.onGround).toBe(true);
    s = step(s, input(0, 0, true), DT, []);
    expect(s.onGround).toBe(false);
  });

  test("control in the air is reduced", () => {
    let s: MotionState = { ...atRest([0, 5, 0]), onGround: false };
    for (let i = 0; i < 6; i++) s = step(s, input(0, 1), DT, []);
    expect(hspeed(s)).toBeCloseTo(3, 3);
  });

  test("there is no friction in the air", () => {
    const s: MotionState = { pos: [0, 5, 0], vel: [0, 0, -8], onGround: false, ability: readyAbility() };
    expect(hspeed(step(s, input(0, 0), DT, []))).toBeCloseTo(8, 3);
  });

  test("diagonal input is not faster", () => {
    let s = atRest([0, 0, 0]);
    for (let i = 0; i < 10; i++) s = step(s, input(1, 1), DT, []);
    expect(hspeed(s)).toBeCloseTo(MAX_SPEED, 4);
  });

  test("oversized input is clamped", () => {
    let s = atRest([0, 0, 0]);
    for (let i = 0; i < 10; i++) s = step(s, input(0, 50), DT, []);
    expect(hspeed(s)).toBeCloseTo(MAX_SPEED, 3);
  });

  test("hands back a new state, never the one passed in", () => {
    const s = atRest([0, 0, 0]);
    const next = step(s, input(0, 1), DT, []);
    expect(next).not.toBe(s);
    expect(s.vel).toEqual([0, 0, 0]);
  });

  // ---- collision (plan: docs/plans/arena.md, C1-C8; boxes as in the server's placeholder arena) ----
  const box = (centre: [number, number, number], size: [number, number, number]): Aabb => ({
    min: [centre[0] - size[0] / 2, centre[1] - size[1] / 2, centre[2] - size[2] / 2],
    max: [centre[0] + size[0] / 2, centre[1] + size[1] / 2, centre[2] + size[2] / 2],
  });
  const northWall = box([0, 2, 28.5], [42, 4, 1]);
  const eastWall = box([20.5, 2, 0], [1, 4, 56]);
  const lowCover = box([12, 0.6, 16], [2, 1.2, 2]);
  const yawed = (move_x: number, move_z: number, yaw: number, jump = false): InputFrame => ({ ...input(move_x, move_z, jump), yaw });

  test("walls stop a runner flush against them", () => {
    let s = atRest([0, 0, 27]);
    let hit: number | null = null;
    for (let tick = 1; tick <= 10; tick++) {
      s = step(s, yawed(0, 1, Math.PI), DT, [northWall]);
      expect(s.pos[2]).toBeLessThanOrEqual(27.6 + 1e-4);
      if (hit === null && s.vel[2] === 0) hit = tick;
    }
    expect(hit).toBe(4);
    expect(s.pos[2]).toBeCloseTo(27.6, 4);
  });

  test("a runner slides along a wall", () => {
    const s = step({ pos: [19.6, 0, 0], vel: [8, 0, 8], onGround: true, ability: readyAbility() }, input(1, -1), DT, [eastWall]);
    expect(s.pos[0]).toBeCloseTo(19.6, 4);
    expect(s.vel[0]).toBe(0);
    expect(s.pos[2]).toBeGreaterThan(0);
    expect(s.vel[2]).toBeGreaterThan(0);
  });

  test("a duelist can stand on cover", () => {
    let s = atRest([12, 1.2, 16]);
    for (let i = 0; i < 10; i++) s = step(s, input(0, 0), DT, [lowCover]);
    expect(s.pos[1]).toBeCloseTo(1.2, 4);
    expect(s.onGround).toBe(true);
  });

  test("walking off cover falls", () => {
    let s = atRest([12, 1.2, 16]);
    let fell = false;
    for (let i = 0; i < 30; i++) {
      s = step(s, input(1, 0), DT, [lowCover]);
      if (s.pos[0] > 13.4 && !s.onGround) fell = true;
    }
    expect(fell).toBe(true);
    expect([s.pos[1], s.onGround]).toEqual([0, true]);
  });

  test("low cover is too high to jump onto", () => {
    let s = atRest([12, 0, 18]);
    for (let i = 0; i < 60; i++) {
      s = step(s, input(0, 1, s.onGround), DT, [lowCover]);
      const inside =
        s.pos[0] - BODY_HALF < lowCover.max[0] && s.pos[0] + BODY_HALF > lowCover.min[0] &&
        s.pos[2] - BODY_HALF < lowCover.max[2] && s.pos[2] + BODY_HALF > lowCover.min[2] &&
        s.pos[1] < lowCover.max[1] && s.pos[1] + BODY_HEIGHT > lowCover.min[1];
      expect(inside).toBe(false);
      expect(s.pos[1]).toBeLessThan(1.2);
    }
  });

  test("a ceiling stops a jump", () => {
    const ceiling: Aabb[] = [{ min: [-2, 2.5, -2], max: [2, 3, 2] }];
    let s = step(atRest([0, 0, 0]), input(0, 0, true), DT, ceiling);
    for (let t = 2; t <= 5; t++) s = step(s, input(0, 0), DT, ceiling);
    expect(s.pos[1]).toBeCloseTo(0.7, 4);
    expect(s.vel[1]).toBe(0);
    expect(step(s, input(0, 0), DT, ceiling).pos[1]).toBeLessThan(0.7);
  });

  test("gravity on the ground keeps a duelist on it", () => {
    let s = atRest([0, 0, 0]);
    for (let i = 0; i < 5; i++) {
      s = step(s, input(0, 0), DT, []);
      expect([s.pos[1], s.vel[1], s.onGround]).toEqual([0, 0, true]);
    }
  });
});

describe("traits (plan traits D2, D3)", () => {
  test("T1: each piece has its trait", () => {
    expect((["pawn", "knight", "bishop", "rook", "queen", "king"] as const).map(traitFor)).toEqual([
      "charge",
      "double_jump",
      "diagonal_dash",
      "sprint",
      "dash",
      "blink",
    ]);
  });

  test("T13: a duelist at rest has its trait ready", () => {
    expect(atRest([1, 0, 2]).ability).toEqual({ cooldown: 0, active: 0, dir: [0, 0], airJumpUsed: false, held: false });
  });

  test("the wire's ability state maps onto the client's", () => {
    expect(abilityFromWire({ cooldown: 42, active: 3, dir: [0.6, -0.8], air_jump_used: true, held: true })).toEqual({
      cooldown: 42,
      active: 3,
      dir: [0.6, -0.8],
      airJumpUsed: true,
      held: true,
    });
  });
});

/** The server's placeholder arena boxes, from the shared fixture (plan arena-model D3). */
const ARENA: Aabb[] = JSON.parse(
  readFileSync(new URL("../../../shared/arenas/placeholder.json", import.meta.url), "utf8"),
).boxes;

/** A frame with movement input and the trait key held or not (yaw 0, facing -z). */
const ab = (move_x: number, move_z: number, ability: boolean): InputFrame => ({ ...input(move_x, move_z), ability });
const tstep = (s: MotionState, i: InputFrame, t: Trait, boxes: readonly Aabb[] = []) => step(s, i, DT, boxes, t);
/** One real tick: for tick-counted trait timings (plan tick-60 D4). */
const ttick = (s: MotionState, i: InputFrame, t: Trait, boxes: readonly Aabb[] = []) => step(s, i, TICK_DT, boxes, t);
const started = (s: MotionState, t: Trait) => s.ability.cooldown === traitCooldown(t);

describe("trait edge, cooldown and the queen's dash (traits T2-T5, T8)", () => {
  test("T2: holding the key starts the trait once", () => {
    let s = atRest([0, 0, 0]);
    let starts = 0;
    for (let i = 0; i < 10; i++) {
      s = tstep(s, ab(0, 1, true), "dash");
      if (started(s, "dash")) starts++;
    }
    expect(starts).toBe(1);
    s = tstep(s, ab(0, 1, false), "dash");
    s = tstep(s, ab(0, 1, true), "dash");
    expect(started(s, "dash")).toBe(false);
  });

  test("T3: the cooldown allows the next start a cooldown after the press", () => {
    const run = (again: number) => {
      let s = atRest([0, 0, 0]);
      for (let frame = 1; frame <= again; frame++) {
        s = ttick(s, ab(0, 0, frame === 1 || frame === again), "dash");
        if (frame === 1) expect(s.ability.cooldown).toBe(DASH_COOLDOWN);
      }
      return started(s, "dash");
    };
    expect(run(DASH_COOLDOWN)).toBe(false);
    expect(run(DASH_COOLDOWN + 1)).toBe(true);
  });

  test("T4: a dash runs 0.2 s at 20 m/s, then normal movement resumes", () => {
    let s = ttick(atRest([0, 0, 0]), ab(0, 1, true), "dash");
    expect(s.ability.active).toBe(DASH_TICKS - 1);
    for (let i = 1; i < DASH_TICKS; i++) s = ttick(s, ab(0, 1, false), "dash");
    expect(s.ability.active).toBe(0);
    expect(s.pos[2]).toBeCloseTo(-4, 3);
    expect(s.vel[2]).toBeCloseTo(-20, 3);
    expect(hspeed(ttick(s, ab(0, 1, false), "dash"))).toBeCloseTo(20 - 60 * TICK_DT, 3);
    expect(hspeed(ttick(s, ab(0, 0, false), "dash"))).toBeCloseTo(20 - 50 * TICK_DT, 3);
  });

  test("T5: the queen dashes along the input or the facing", () => {
    const dir = (i: InputFrame) => tstep(atRest([0, 0, 0]), i, "dash").ability.dir;
    expect(dir(ab(0, 0, true))).toEqual([-0, -1]);
    expect(dir(ab(1, 0, true))).toEqual([1, -0]);
    const d = dir(ab(1, 1, true));
    expect(d[0]).toBeCloseTo(Math.SQRT1_2, 4);
    expect(d[1]).toBeCloseTo(-Math.SQRT1_2, 4);
  });

  test("T8: a dash head-on into a wall stops there", () => {
    let s = tstep(atRest([0, 0, -26]), ab(0, 0, true), "dash", ARENA);
    for (let i = 0; i < 2; i++) s = tstep(s, ab(0, 0, false), "dash", ARENA);
    expect(s.pos[2]).toBeCloseTo(-27.6, 4);
    expect(s.ability.active).toBe(0);
  });

  test("T8b: a glancing dash slides along a wall", () => {
    const [c, h] = [Math.cos(Math.PI / 6), Math.sin(Math.PI / 6)];
    // 0.1 s of dashing: half of it.
    const frames = ticks(100);
    let s = ttick(atRest([19, 0, 0]), ab(c, h, true), "dash", ARENA);
    for (let i = 1; i < frames; i++) s = ttick(s, ab(c, h, false), "dash", ARENA);
    expect(s.pos[0]).toBeCloseTo(19.6, 4);
    expect(s.ability.active).toBe(DASH_TICKS - frames);
    expect(s.vel[2]).toBeCloseTo(-10, 3);
  });
});

describe("bishop and pawn traits (traits T6, T7)", () => {
  const r = Math.SQRT1_2;
  const is = (d: [number, number], x: number, z: number) => {
    expect(d[0]).toBeCloseTo(x, 4);
    expect(d[1]).toBeCloseTo(z, 4);
  };

  test("T6: the bishop dashes along the diagonal nearest its input", () => {
    const dir = (i: InputFrame) => tstep(atRest([0, 0, 0]), i, "diagonal_dash").ability.dir;
    is(dir(ab(1, 1, true)), r, -r);
    is(dir(ab(-1, 0, true)), -r, -r);
    is(dir(ab(1, -1, true)), r, r);
    is(dir(ab(0, 0, true)), -r, -r);
    const s = ttick(atRest([0, 0, 0]), ab(1, 1, true), "diagonal_dash");
    expect([s.ability.active, s.ability.cooldown]).toEqual([DASH_TICKS - 1, DASH_COOLDOWN]);
  });

  test("T7: the pawn charges along its facing only", () => {
    let s = ttick(atRest([0, 0, 0]), ab(1, 0, true), "charge");
    expect([s.ability.active, s.ability.cooldown]).toEqual([CHARGE_TICKS - 1, CHARGE_COOLDOWN]);
    is(s.ability.dir, 0, -1);
    for (let i = 1; i < CHARGE_TICKS; i++) s = ttick(s, ab(1, 0, false), "charge");
    expect(s.ability.active).toBe(0);
    expect(s.pos[0]).toBeCloseTo(0, 3);
    expect(s.pos[2]).toBeCloseTo(-7, 3);
    expect(hspeed(s)).toBeCloseTo(14, 3);
  });
});

describe("king blink (traits T9)", () => {
  test("T9: the king blinks one square along its input", () => {
    let s = ttick(atRest([0, 0, 0]), ab(0, 0, true), "blink");
    expect(s.pos[2]).toBeCloseTo(-4, 3);
    expect(s.pos[0]).toBeCloseTo(0, 3);
    expect(s.vel).toEqual([0, 0, 0]);
    expect([s.ability.cooldown, s.ability.active]).toEqual([BLINK_COOLDOWN, 0]);
    s = ttick(atRest([0, 0, 0]), ab(1, 0, true), "blink");
    expect(s.pos[0]).toBeCloseTo(4 + 60 * TICK_DT * TICK_DT, 3);
  });

  test("T9: a blink stops before walls and never crosses them", () => {
    const overlaps = (p: number[], b: Aabb) =>
      p[0] - BODY_HALF < b.max[0] &&
      p[0] + BODY_HALF > b.min[0] &&
      p[2] - BODY_HALF < b.max[2] &&
      p[2] + BODY_HALF > b.min[2] &&
      p[1] < b.max[1] &&
      p[1] + BODY_HEIGHT > b.min[1];
    const clear = (s: MotionState) => ARENA.every((b) => !overlaps(s.pos, b));
    const blinkFrom = (from: [number, number, number]) =>
      tstep({ ...atRest(from), onGround: from[1] === 0 }, ab(0, 0, true), "blink", ARENA);
    let s = blinkFrom([0, 0, -25.6]);
    expect(clear(s)).toBe(true);
    expect(s.pos[2]).toBeGreaterThanOrEqual(-27.6 - 1e-4);
    expect(s.pos[2]).toBeLessThanOrEqual(-27.4);
    s = blinkFrom([0, 0, -26.5]);
    expect(clear(s)).toBe(true);
    expect(s.pos[2]).toBeGreaterThan(-28);
    s = blinkFrom([12, 2, 19]);
    expect(s.pos[2]).toBeCloseTo(15, 3);
    expect(clear(s)).toBe(true);
    expect(s.pos[1]).toBeGreaterThan(1.2);
  });
});

describe("knight double jump (traits T10)", () => {
  test("T10: the knight jumps once more in the air until it lands", () => {
    const jump = (s: MotionState, t: Trait) => tstep(s, input(0, 0, true), t);
    const fall = (s: MotionState, t: Trait) => tstep(s, input(0, 0, false), t);
    const afterJump = 6.5 - GRAVITY * DT;
    let s = jump(atRest([0, 0, 0]), "double_jump");
    expect(s.vel[1]).toBeCloseTo(afterJump, 4);
    expect(s.ability.airJumpUsed).toBe(false);
    for (let i = 0; i < 5; i++) s = fall(s, "double_jump");
    s = jump(s, "double_jump");
    expect(s.vel[1]).toBeCloseTo(afterJump, 4);
    expect(s.ability.airJumpUsed).toBe(true);
    const vy = s.vel[1];
    s = jump(s, "double_jump");
    expect(s.vel[1]).toBeCloseTo(vy - GRAVITY * DT, 4);
    while (!s.onGround) s = fall(s, "double_jump");
    expect(s.ability.airJumpUsed).toBe(false);
    let q = fall(jump(atRest([0, 0, 0]), "dash"), "dash");
    const qy = q.vel[1];
    q = jump(q, "dash");
    expect(q.vel[1]).toBeCloseTo(qy - GRAVITY * DT, 4);
  });
});

describe("rook sprint (traits T11, T11b, T12)", () => {
  const headingOff = (s: MotionState, x: number, z: number) =>
    (Math.acos(Math.max(-1, Math.min(1, (s.vel[0] * x + s.vel[2] * z) / (hspeed(s) * Math.hypot(x, z))))) * 180) / Math.PI;

  test("T11: the rook sprints to 13 m/s and eases back when it lets go", () => {
    let s = atRest([0, 0, 0]);
    for (const expected of [2, 4, 6, 8, 10, 12, 13, 13]) {
      s = tstep(s, ab(0, 1, true), "sprint");
      expect(hspeed(s)).toBeCloseTo(expected, 3);
    }
    for (const expected of [11, 9, 8]) {
      s = tstep(s, ab(0, 1, false), "sprint");
      expect(hspeed(s)).toBeCloseTo(expected, 3);
    }
  });

  test("T11/T11b: a sprint turns at most 90 degrees a second", () => {
    const running: MotionState = { ...atRest([0, 0, 0]), vel: [0, 0, -13] };
    const turn: InputFrame = { ...ab(0, 1, true), yaw: -Math.PI / 2 };
    expect(headingOff(tstep(running, turn, "sprint"), 0, -1)).toBeCloseTo(3, 1);
    const back: InputFrame = { ...ab(0, 1, true), yaw: Math.PI };
    expect(headingOff(tstep(running, back, "sprint"), 0, -1)).toBeCloseTo(3, 1);
    expect(headingOff(tstep(atRest([0, 0, 0]), turn, "sprint"), 1, 0)).toBeLessThan(0.01);
  });

  test("T11: sprint needs forward input and the ground", () => {
    let s = atRest([0, 0, 0]);
    for (let i = 0; i < 10; i++) s = tstep(s, ab(1, 0, true), "sprint");
    expect(hspeed(s)).toBeCloseTo(8, 3);
    const flying: MotionState = { pos: [0, 3, 0], vel: [0, 0, -13], onGround: false, ability: readyAbility() };
    expect(hspeed(tstep(flying, ab(0, 1, true), "sprint"))).toBeCloseTo(12.5, 3);
  });

  test("T12: traits without a cooldown never set one", () => {
    for (const t of ["sprint", "double_jump"] as const) {
      const s = tstep(atRest([0, 0, 0]), ab(0, 1, true), t);
      expect([s.ability.cooldown, s.ability.active]).toEqual([0, 0]);
    }
  });
});

test("T10: a knight that walked off a ledge still has its air jump", () => {
  const falling: MotionState = { pos: [0, 1.2, 0], vel: [0, 0, 0], onGround: false, ability: readyAbility() };
  const s = tstep(falling, input(0, 0, true), "double_jump");
  expect(s.vel[1]).toBeCloseTo(6.5 - GRAVITY * DT, 4);
  expect(s.ability.airJumpUsed).toBe(true);
});

describe("ramps (plan ramps M1-M12)", () => {
  const RAMP: Ramp = { min: [-1, 0, -2], max: [1, 0.9, 2], rise: "neg_z" };
  const PLATFORM: Aabb = { min: [-1, 0, -6], max: [1, 0.9, -2] };
  const rstep = (s: MotionState, i: InputFrame, boxes: Aabb[] = [], t: Trait | null = null) =>
    step(s, i, DT, boxes, t, [RAMP]);
  const under = (z: number) => rampSurface(RAMP, 0, Math.max(z - BODY_HALF, -2));

  test("M1: walking up a ramp onto a platform", () => {
    let s = atRest([0, 0, 3]);
    while (s.pos[2] > -4) {
      s = rstep(s, input(0, 1), [PLATFORM]);
      expect(s.onGround).toBe(true);
      if (s.pos[2] - BODY_HALF < 2 && s.pos[2] > -2.4) expect(s.pos[1]).toBeCloseTo(under(s.pos[2]), 3);
    }
    expect(s.pos[1]).toBeCloseTo(0.9, 3);
  });

  test("M2: walking down a ramp stays on the ground", () => {
    let s = atRest([0, 0.9, -2.5]);
    for (let i = 0; i < 40; i++) {
      s = rstep(s, input(0, -1), [PLATFORM]);
      expect(s.onGround).toBe(true);
      if (s.pos[2] > -2.4 && s.pos[2] - BODY_HALF < 2) expect(s.pos[1]).toBeCloseTo(under(s.pos[2]), 3);
    }
    expect(s.pos[2]).toBeGreaterThan(2.4);
    expect(s.pos[1]).toBeCloseTo(0, 3);
  });

  test("M3/M4: the high end and a high side block like walls", () => {
    let s = atRest([0, 0, -3]);
    for (let i = 0; i < 20; i++) s = rstep(s, input(0, -1));
    expect(s.pos[2]).toBeCloseTo(-2.4, 3);
    expect(s.vel[2]).toBe(0);
    s = atRest([3, 0, -1.5]);
    for (let i = 0; i < 20; i++) s = rstep(s, input(-1, 0));
    expect(s.pos[0]).toBeCloseTo(1.4, 3);
    expect(s.pos[1]).toBeCloseTo(0, 3);
  });

  test("M5: falling onto a ramp lands on its surface", () => {
    let s: MotionState = { ...atRest([0, 2, 0]), onGround: false };
    for (let i = 0; i < 30; i++) s = rstep(s, input(0, 0));
    expect(s.onGround).toBe(true);
    expect(s.pos[1]).toBeCloseTo(0.54, 3);
  });

  test("M6: a jump leaves the ramp", () => {
    const s = rstep(atRest([0, 0.45, 0.4]), input(0, 0, true));
    expect(s.onGround).toBe(false);
    expect(s.pos[1]).toBeGreaterThan(0.45);
  });

  test("M7: boxes still need a jump", () => {
    const stepBox: Aabb = { min: [-1, 0, -2], max: [1, 0.3, 2] };
    let s = atRest([0, 0, 3]);
    for (let i = 0; i < 20; i++) s = step(s, input(0, 1), DT, [stepBox]);
    expect(s.pos[2]).toBeCloseTo(2.4, 3);
    expect(s.pos[1]).toBeCloseTo(0, 3);
  });

  test("M10: the low part of a side can be stepped onto", () => {
    let s = atRest([3, 0, 1.5]);
    while (s.pos[0] > 0) s = rstep(s, input(-1, 0));
    expect(s.onGround).toBe(true);
    expect(s.pos[1]).toBeCloseTo(rampSurface(RAMP, 0, 1.1), 3);
  });

  test("M11: walking off a high side falls", () => {
    let s = atRest([0.5, under(-1.5), -1.5]);
    while (s.pos[0] < 1.45) s = rstep(s, input(1, 0));
    s = rstep(s, input(1, 0));
    expect(s.onGround).toBe(false);
    expect(s.pos[1]).toBeLessThan(under(-1.5));
  });

  test("M12: a rising body lifted by a ramp does not land", () => {
    const s = rstep(
      { pos: [0, 0.1, 1], vel: [0, 3, -8], onGround: false, ability: { ...readyAbility(), airJumpUsed: true } },
      input(0, 1),
      [],
      "double_jump",
    );
    expect(s.onGround).toBe(false);
    expect(s.ability.airJumpUsed).toBe(true);
    expect(s.pos[1]).toBeGreaterThanOrEqual(rampSurface(RAMP, 0, 0.33) - 1e-3);
  });
});

describe("traits on ramps (plan ramps M8, M9)", () => {
  const RAMP: Ramp = { min: [-1, 0, -2], max: [1, 0.9, 2], rise: "neg_z" };
  const under = (z: number) => rampSurface(RAMP, 0, Math.max(z - BODY_HALF, -2));
  const rt = (s: MotionState, i: InputFrame, t: Trait) => step(s, i, DT, [], t, [RAMP]);

  test("M8: a dash climbs a ramp", () => {
    let s = rt(atRest([0, 0, 3]), ab(0, 0, true), "dash");
    for (let i = 0; i < 5; i++) s = rt(s, ab(0, 0, false), "dash");
    expect(s.pos[2]).toBeCloseTo(-1, 3);
    expect(s.pos[1]).toBeCloseTo(under(-1), 3);
    expect(s.onGround).toBe(true);
  });

  test("M9: a blink follows a ramp up and stops at its high end", () => {
    let s = rt(atRest([0, 0, 2.5]), ab(0, 0, true), "blink");
    expect(s.pos[2]).toBeCloseTo(-1.5, 3);
    expect(s.pos[1]).toBeCloseTo(0.8775, 3);
    s = rt(atRest([0, 0, -5]), { ...ab(0, 0, true), yaw: Math.PI }, "blink");
    expect(s.pos[2]).toBeLessThanOrEqual(-2.4 + 1e-3);
    expect(s.pos[1]).toBeCloseTo(0, 3);
  });
});

describe("ramps: more shapes (review)", () => {
  const RAMP: Ramp = { min: [-1, 0, -2], max: [1, 0.9, 2], rise: "neg_z" };
  const under = (z: number) => rampSurface(RAMP, 0, Math.max(z - BODY_HALF, -2));

  test("walking off a low box lands on the floor, off a tall one falls", () => {
    const off = (top: number) => {
      const b: Aabb = { min: [-1, 0, -1], max: [1, top, 1] };
      let s = atRest([0, top, 0]);
      while (s.pos[2] > -1.4) s = step(s, input(0, 1), DT, [b]);
      return s;
    };
    const low = off(0.3);
    expect(low.onGround).toBe(true);
    expect(low.pos[1]).toBeCloseTo(0, 3);
    expect(off(0.5).onGround).toBe(false);
  });

  test("a ramp rising along x is walked up too", () => {
    const ramp: Ramp = { min: [-2, 0, -1], max: [2, 0.9, 1], rise: "pos_x" };
    const fwd: InputFrame = { ...input(0, 1), yaw: -Math.PI / 2 };
    let s = atRest([-3, 0, 0]);
    while (s.pos[0] < 1) {
      s = step(s, fwd, DT, [], null, [ramp]);
      expect(s.onGround).toBe(true);
    }
    expect(s.pos[1]).toBeCloseTo(rampSurface(ramp, Math.min(s.pos[0] + BODY_HALF, 2), 0), 3);
  });

  test("over two ramps the higher one holds the body", () => {
    const low: Ramp = { min: [-1, 0, -2], max: [0, 0.3, 2], rise: "neg_z" };
    let s: MotionState = { ...atRest([0, 2, 0]), onGround: false };
    for (let i = 0; i < 30; i++) s = step(s, input(0, 0), DT, [], null, [low, RAMP]);
    expect(s.pos[1]).toBeCloseTo(under(0), 3);
  });
});

// --- Wall flicker (plan wall-flicker D3, M6) ---

/** A kit arena's boxes and ramps, from the shared JSON the server embeds. */
function kitArena(name: string): { boxes: Aabb[]; ramps: Ramp[] } {
  return JSON.parse(readFileSync(new URL(`../../../shared/arenas/${name}.json`, import.meta.url), "utf8"));
}

const EPS = 1e-4;
/** The step's box overlap with the plan's tolerance (D1): used only to pick the faces to test. */
const overlapsTol = (p: Vec3, b: Aabb) =>
  p[0] - BODY_HALF < b.max[0] - EPS &&
  p[0] + BODY_HALF > b.min[0] + EPS &&
  p[2] - BODY_HALF < b.max[2] - EPS &&
  p[2] + BODY_HALF > b.min[2] + EPS &&
  p[1] < b.max[1] - EPS &&
  p[1] + BODY_HEIGHT > b.min[1] + EPS;
/** Does a body's footprint at `p` overlap a ramp's (the filter only: ramps change the height). */
const onRamp = (p: Vec3, r: Ramp) =>
  p[0] - BODY_HALF < r.max[0] && p[0] + BODY_HALF > r.min[0] && p[2] - BODY_HALF < r.max[2] && p[2] + BODY_HALF > r.min[2];

/** A world direction (dx, dz) as a frame at yaw 0 (wish = (move_x, -move_z)). */
const toward = (dx: number, dz: number) => input(dx, -dz);

interface Face {
  label: string;
  start: Vec3;
  normal: 0 | 2;
  /** Unit direction out of the box along the normal. */
  out: 1 | -1;
}

/** Every reachable x/z face of `arena`, the body flush at the server's f32 push-out position. */
function faces(name: string): { arena: { boxes: Aabb[]; ramps: Ramp[] }; tested: Face[]; total: number } {
  const arena = kitArena(name);
  const f = Math.fround;
  const tested: Face[] = [];
  let total = 0;
  arena.boxes.forEach((b, i) => {
    for (const normal of [0, 2] as const) {
      for (const out of [-1, 1] as const) {
        if (b.max[1] <= 0 || b.min[1] >= BODY_HEIGHT) continue; // never touches a body on the floor
        total++;
        const tangent = normal === 0 ? 2 : 0;
        const start: Vec3 = [0, 0, 0];
        start[normal] = out < 0 ? f(f(b.min[normal]) - f(BODY_HALF)) : f(f(b.max[normal]) + f(BODY_HALF));
        start[tangent] = f((b.min[tangent] + b.max[tangent]) / 2);
        const blocked = arena.boxes.some((o, j) => j !== i && overlapsTol(start, o)) || arena.ramps.some((r) => onRamp(start, r));
        if (blocked) continue;
        tested.push({ label: `${name} box ${i} ${normal === 0 ? "x" : "z"}${out < 0 ? "min" : "max"}`, start, normal, out });
      }
    }
  });
  return { arena, tested, total };
}

describe("box overlap tolerance (plan wall-flicker D1)", () => {
  // Box x 0..2 (floor to 2 m, z -5..5); a body at rest `overlap` m inside its x min face.
  const box: Aabb = { min: [0, 0, -5], max: [2, 2, 5] };
  const sliver = (overlap: number) => atRest([-BODY_HALF + overlap, 0, 0]);

  test("M4: an overlap thinner than the tolerance is touching: nothing moves", () => {
    const s = sliver(5e-5);
    expect(step(s, input(0, 0), TICK_DT, [box]).pos).toEqual(s.pos);
  });

  test("M4: an overlap thicker than the tolerance is pushed out", () => {
    const s = sliver(2e-4);
    expect(step(s, input(0, 0), TICK_DT, [box]).pos[0]).not.toBe(s.pos[0]);
  });
});

describe("zero-velocity push-out goes to the nearer face (plan wall-flicker D2, M5)", () => {
  /** A body at rest with its centre at x `cx`, inside a box spanning x `x0..x1`, after one step. */
  const pushed = (cx: number, x0: number, x1: number) =>
    step(atRest([cx, 0, 0]), input(0, 0), TICK_DT, [{ min: [x0, 0, -5], max: [x1, 2, 5] }]).pos[0];

  test("the min side when the centre is below the box's middle, else the max side", () => {
    expect(pushed(0.2, 0, 2)).toBe(-BODY_HALF);
    expect(pushed(1.8, 0, 2)).toBe(2 + BODY_HALF);
    expect(pushed(1, 0, 2)).toBe(2 + BODY_HALF); // a tie: max
  });

  test("past a thin wall's middle it lands on the far side (documented, D2)", () => {
    expect(pushed(0.15, 0, 0.2)).toBe(0.2 + BODY_HALF);
  });
});

describe("a duelist against a wall stays flush (plan wall-flicker M6)", () => {
  // Every kit arena (plan map-pool M1b): each generated arena but the placeholder.
  const KIT = readdirSync(new URL("../../../shared/arenas/", import.meta.url))
    .filter((f) => f.endsWith(".json") && f !== "placeholder.json")
    .map((f) => f.replace(".json", ""));
  for (const name of KIT) {
    test(`${name}: standing, pushing in and sliding along every face, from the server's f32 position`, () => {
      const { arena, tested, total } = faces(name);
      // A sanity floor on coverage: a face starting inside a neighbour is skipped, and Split's decks (grids of
      // overlapping platforms against the perimeter) leave ≈ 21 % of its faces testable (plan map-pool).
      expect(tested.length).toBeGreaterThan(total / 5);
      const failures: string[] = [];
      for (const face of tested) {
        const into = face.normal === 0 ? toward(-face.out, 0) : toward(0, -face.out);
        const along = (s: 1 | -1) => (face.normal === 0 ? toward(0, s) : toward(s, 0));
        const cases: [string, InputFrame, boolean][] = [
          ["standing", input(0, 0), true],
          ["into", into, true],
          ["along+", along(1), false],
          ["along-", along(-1), false],
        ];
        for (const [what, frame, flat] of cases) {
          let s = atRest(face.start);
          for (let t = 0; t < ticks(1000); t++) {
            s = step(s, frame, TICK_DT, arena.boxes, null, arena.ramps);
            const off = Math.abs(s.pos[face.normal] - face.start[face.normal]);
            if (off > 0.01 || (flat && s.pos[1] > face.start[1])) {
              failures.push(`${face.label} ${what}: tick ${t} at [${s.pos.map((v) => v.toFixed(3))}]`);
              break;
            }
          }
        }
      }
      expect(failures).toEqual([]);
    });
  }
});
