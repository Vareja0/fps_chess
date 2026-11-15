import { describe, expect, test } from "vitest";
import type { InputFrame, Vec3 } from "../net/protocol";
import { Predictor } from "./prediction";

const TICK_MOVE = 8 / 30;

const forward = (seq: number): InputFrame => ({
  seq,
  move_x: 0,
  move_z: 1,
  yaw: 0,
  pitch: 0,
  fire: false,
  reload: false,
});

const near = (a: Vec3, b: Vec3) => a.forEach((v, i) => expect(v).toBeCloseTo(b[i], 6));

describe("Predictor smoothing", () => {
  test("draws between the start and end of the latest tick", () => {
    const p = new Predictor();
    p.reset([0, 0, 0]);
    p.apply(forward(1));
    near(p.drawn(0), [0, 0, 0]);
    near(p.drawn(1), [0, 0, -TICK_MOVE]);
    near(p.pos, [0, 0, -TICK_MOVE]);
    near(p.drawn(0.5), [0, 0, -TICK_MOVE / 2]);
  });

  test("clamps the blend factor", () => {
    const p = new Predictor();
    p.reset([0, 0, 0]);
    p.apply(forward(1));
    near(p.drawn(-1), [0, 0, 0]);
    near(p.drawn(2), [0, 0, -TICK_MOVE]);
  });

  test("a tick without input settles on the current position", () => {
    const p = new Predictor();
    p.reset([0, 0, 0]);
    p.apply(forward(1));
    p.hold();
    near(p.drawn(0), p.pos);
    near(p.drawn(1), p.pos);
  });

  test("a reset does not slide from the old position", () => {
    const p = new Predictor();
    p.reset([0, 0, 0]);
    p.apply(forward(1));
    p.reset([5, 0, 5]);
    near(p.drawn(0), [5, 0, 5]);
    near(p.drawn(1), [5, 0, 5]);
  });

  test("a server correction moves the whole blend", () => {
    const p = new Predictor();
    p.reset([0, 0, 0]);
    p.apply(forward(1));
    p.apply(forward(2));
    const before = p.drawn(0.5);
    // Server agrees with seq 1: nothing changes.
    p.reconcile([0, 0, -TICK_MOVE], 1);
    near(p.drawn(0.5), before);
    // Server is 1 m off on x after seq 1: both ends shift by +1 x.
    p.reconcile([1, 0, -TICK_MOVE], 1);
    near(p.drawn(0), [1, 0, -TICK_MOVE]);
    near(p.drawn(1), [1, 0, -2 * TICK_MOVE]);
    near(p.drawn(0.5), [before[0] + 1, before[1], before[2]]);
    // Everything acked: prev moves with the correction.
    p.reconcile([3, 0, -2 * TICK_MOVE], 2);
    near(p.drawn(0), [3, 0, -TICK_MOVE]);
    near(p.drawn(1), [3, 0, -2 * TICK_MOVE]);
  });

  test("a correction right after a reset moves both ends", () => {
    const p = new Predictor();
    p.reset([0, 0, 0]);
    p.reconcile([2, 0, 0], 0);
    near(p.drawn(0), [2, 0, 0]);
    near(p.drawn(1), [2, 0, 0]);
  });

  test("replays unacked inputs on top of the server position", () => {
    const p = new Predictor();
    p.reset([0, 0, 0]);
    p.apply(forward(1));
    p.apply(forward(2));
    p.apply(forward(3));
    p.reconcile([0, 0, -TICK_MOVE], 1);
    near(p.pos, [0, 0, -3 * TICK_MOVE]);
  });

  test("hands out copies, never its own arrays", () => {
    const start: Vec3 = [0, 0, 0];
    const p = new Predictor();
    p.reset(start);
    start[0] = 9;
    near(p.drawn(0), [0, 0, 0]);
    const d = p.drawn(1);
    d[0] = 9;
    near(p.drawn(1), [0, 0, 0]);
  });
});
