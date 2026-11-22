import { describe, expect, test } from "vitest";
import { TICK_DT, ticks, type Aabb, type InputFrame, type Vec3 } from "../net/protocol";
import { DASH_COOLDOWN, frameFor, neutralFrame, readyAbility, type MotionState } from "./movement";
import { Predictor } from "./prediction";

/** One tick from rest at 60 m/s²: 60 × dt m/s, moving that × dt (plan tick-60 D4). */
const FIRST_SPEED = 60 * TICK_DT;
const FIRST_TICK = FIRST_SPEED * TICK_DT;

const forward = (seq: number): InputFrame => ({
  seq,
  move_x: 0,
  move_z: 1,
  yaw: 0,
  pitch: 0,
  fire: false,
  reload: false,
  jump: false,
  ability: false,
  view_tick: 0,
});

const near = (a: Vec3, b: Vec3) => a.forEach((v, i) => expect(v).toBeCloseTo(b[i], 6));
const server = (pos: Vec3, vel: Vec3, onGround = true): MotionState => ({ pos, vel, onGround, ability: readyAbility() });

describe("Predictor with a trait (plan traits D11, C1)", () => {
  const dash = (seq: number): InputFrame => ({ ...forward(seq), ability: true });

  test("prediction uses the trait set for the duel", () => {
    const p = new Predictor();
    p.reset([0, 0, 0]);
    p.setTrait("dash");
    p.apply(dash(1));
    expect(p.state.vel[2]).toBeCloseTo(-20, 3);
    expect(p.state.ability.cooldown).toBe(DASH_COOLDOWN);
  });

  test("with no trait set, the key does nothing", () => {
    const p = new Predictor();
    p.reset([0, 0, 0]);
    p.apply(dash(1));
    expect(p.state.ability.cooldown).toBe(0);
    expect(p.state.vel[2]).toBeCloseTo(-FIRST_SPEED, 3);
  });

  test("reconcile replays an unacked dash exactly", () => {
    const p = new Predictor();
    p.reset([0, 0, 0]);
    p.setTrait("dash");
    p.apply(dash(1));
    p.apply(forward(2));
    p.apply(forward(3));
    const predicted = p.state;
    // The server acked frame 1 with the same state the client computed for it.
    const afterOne = new Predictor();
    afterOne.reset([0, 0, 0]);
    afterOne.setTrait("dash");
    afterOne.apply(dash(1));
    p.reconcile(afterOne.state, 1);
    near(p.state.pos, predicted.pos);
    expect(p.state.ability).toEqual(predicted.ability);
  });
});

describe("Predictor on the motion state", () => {
  test("builds up speed like the server", () => {
    const p = new Predictor();
    p.reset([0, 0, 0]);
    // 8 m/s at 60 m/s² takes 0.133 s.
    for (let seq = 1; seq <= Math.ceil(8 / FIRST_SPEED); seq++) p.apply(forward(seq));
    expect(Math.hypot(p.state.vel[0], p.state.vel[2])).toBeCloseTo(8, 3);
  });

  test("draws between the start and end of the latest tick", () => {
    const p = new Predictor();
    p.reset([0, 0, 0]);
    p.apply(forward(1));
    near(p.drawn(0), [0, 0, 0]);
    near(p.drawn(1), [0, 0, -FIRST_TICK]);
    near(p.drawn(0.5), [0, 0, -FIRST_TICK / 2]);
    near(p.drawn(-1), [0, 0, 0]);
    near(p.drawn(2), [0, 0, -FIRST_TICK]);
  });

  test("a tick without input settles the blend", () => {
    const p = new Predictor();
    p.reset([0, 0, 0]);
    p.apply(forward(1));
    p.hold();
    near(p.drawn(0), p.state.pos);
  });

  test("reset puts the player at rest on the ground", () => {
    const p = new Predictor();
    p.reset([0, 0, 0]);
    p.apply(forward(1));
    p.reset([5, 0, 5]);
    expect(p.state).toEqual({ pos: [5, 0, 5], vel: [0, 0, 0], onGround: true, ability: readyAbility() });
    near(p.drawn(0), [5, 0, 5]);
  });

  test("reconcile starts from the server's full state and replays unacked inputs", () => {
    const p = new Predictor();
    p.reset([0, 0, 0]);
    p.apply(forward(1));
    p.apply(forward(2));
    // Server applied seq 1 but says we were already moving faster and 1 m to the right.
    p.reconcile(server([1, 0, -FIRST_TICK], [0, 0, -6]), 1);
    // Replaying seq 2 from vel -6: one tick's acceleration (capped at 8), moved that × dt.
    const speed = Math.min(8, 6 + FIRST_SPEED);
    expect(p.state.vel[2]).toBeCloseTo(-speed, 4);
    near(p.state.pos, [1, 0, -FIRST_TICK - speed * TICK_DT]);
  });

  test("a correction moves the whole blend", () => {
    const p = new Predictor();
    p.reset([0, 0, 0]);
    p.apply(forward(1));
    p.apply(forward(2));
    const before = p.drawn(0.5);
    p.reconcile(server([1, 0, -FIRST_TICK], [0, 0, -FIRST_SPEED]), 1);
    near(p.drawn(0.5), [before[0] + 1, before[1], before[2]]);
  });

  test("dropPending keeps the motion and forgets unacked inputs", () => {
    const p = new Predictor();
    p.reset([0, 0, 0]);
    p.apply(forward(1));
    p.apply(forward(2));
    const kept = p.state;
    p.dropPending();
    expect(p.state).toEqual(kept);
    // A later reconcile replays nothing: the server state is taken as is.
    p.reconcile(server([3, 0, 3], [0, 0, -4]), 0);
    expect(p.state).toEqual({ pos: [3, 0, 3], vel: [0, 0, -4], onGround: true, ability: readyAbility() });
  });

  test("hands out copies, never its own arrays", () => {
    const start: Vec3 = [0, 0, 0];
    const p = new Predictor();
    p.reset(start);
    start[0] = 9;
    expect(p.state.pos[0]).toBe(0);
    p.drawn(1)[0] = 9;
    expect(p.drawn(1)[0]).toBe(0);
  });
});

describe("collision with the arena (plan arena V1)", () => {
  // The placeholder arena's north wall, as in the C1 movement case.
  const northWall: Aabb = { min: [-21, 0, 28], max: [21, 4, 29] };
  const north = (seq: number): InputFrame => ({ ...forward(seq), yaw: Math.PI });

  test("setArena makes prediction stop at a wall like the server (C1)", () => {
    const p = new Predictor();
    p.reset([0, 0, 27]);
    p.setArena([northWall]);
    let hit: number | null = null;
    for (let seq = 1; seq <= ticks(333); seq++) {
      p.apply(north(seq));
      expect(p.state.pos[2]).toBeLessThanOrEqual(27.6 + 1e-4);
      if (hit === null && p.state.vel[2] === 0) hit = seq;
    }
    // 0.6 m from rest at 60 m/s²: about 0.14 s (tick 4 at 30 Hz).
    expect(hit! * TICK_DT).toBeGreaterThan(0.1);
    expect(hit! * TICK_DT).toBeLessThan(0.2);
    expect(p.state.pos[2]).toBeCloseTo(27.6, 4);
  });

  test("setArena is idempotent and replays respect the boxes (resume, rejoin)", () => {
    const p = new Predictor();
    p.reset([0, 0, 27]);
    p.setArena([northWall]);
    // 0.2 s north from 27: at the wall by then.
    const frames = ticks(200);
    for (let seq = 1; seq <= frames; seq++) p.apply(north(seq));
    const at = p.state;
    p.setArena([northWall]); // the same arena again: no rebuild, no reset
    expect(p.state).toEqual(at);
    // An unacked push into the wall, replayed after a reconcile, still stops at it.
    p.apply(north(frames + 1));
    // 2 cm short, moving north: one replayed frame reaches the wall.
    p.reconcile(server([0, 0, 27.58], [0, 0, 2]), frames);
    expect(p.state.pos[2]).toBeCloseTo(27.6, 4);
  });
});

describe("frames while in a duel", () => {
  test("a neutral frame moves nothing and asks for nothing", () => {
    expect(neutralFrame(7, 1.5, -0.2)).toEqual({
      seq: 7,
      move_x: 0,
      move_z: 0,
      yaw: 1.5,
      pitch: -0.2,
      fire: false,
      reload: false,
      jump: false,
      ability: false,
      view_tick: 0,
    });
  });

  test("every running-duel tick sends a frame: real when locked, neutral when not", () => {
    const base = { inDuel: true, open: true, paused: false, locked: true, countingDown: false };
    expect(frameFor(base)).toBe("real");
    expect(frameFor({ ...base, locked: false })).toBe("neutral");
    expect(frameFor({ ...base, paused: true })).toBe("none");
    expect(frameFor({ ...base, open: false })).toBe("none");
    expect(frameFor({ ...base, inDuel: false })).toBe("none");
  });

  test("C1: the duel countdown sends neutral frames even when locked (plan duel-countdown D7)", () => {
    const base = { inDuel: true, open: true, paused: false, locked: true, countingDown: true };
    expect(frameFor(base)).toBe("neutral");
    expect(frameFor({ ...base, countingDown: false })).toBe("real");
    expect(frameFor({ ...base, paused: true })).toBe("none");
    expect(frameFor({ ...base, inDuel: false })).toBe("none");
  });
});
