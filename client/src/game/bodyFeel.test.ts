import { describe, expect, test } from "vitest";
import type { Vec3 } from "../net/protocol";
import {
  BodyFeel,
  DUST_STEP_M,
  HOP_HEIGHT,
  MAX_LEAN,
  MAX_SQUASH,
  MAX_STRETCH,
  SQUASH_RECOVERY_MS,
  type BodyPose,
} from "./bodyFeel";
import { JUMP_SPEED, MAX_SPEED } from "./movement";

const IDENTITY: BodyPose = { offsetY: 0, forward: 0, right: 0, scaleY: 1, scaleXZ: 1 };

/** One update: where the body is drawn, its facing, whether it stands, the step. */
interface Step {
  pos: Vec3;
  yaw?: number;
  onGround?: boolean;
  dt?: number;
}

const run = (steps: Step[], feel = new BodyFeel()): BodyPose[] =>
  steps.map((s) => feel.update(s.pos, s.yaw ?? 0, s.onGround ?? true, s.dt ?? 1000 / 60));

/** `n` frames from `from`, moving at `vel` (m/s), `dt` ms apart; the first frame is at `from`. */
function walk(n: number, vel: Vec3, opts: { from?: Vec3; dt?: number; yaw?: number; onGround?: boolean } = {}): Step[] {
  const [x, y, z] = opts.from ?? [0, 0, 0];
  const dt = opts.dt ?? 1000 / 60;
  return Array.from({ length: n }, (_, k) => ({
    pos: [x + (vel[0] * k * dt) / 1000, y + (vel[1] * k * dt) / 1000, z + (vel[2] * k * dt) / 1000] as Vec3,
    yaw: opts.yaw ?? 0,
    onGround: opts.onGround ?? true,
    dt,
  }));
}

/** The pose lists are equal to 1e-9. */
function expectSamePoses(a: BodyPose[], b: BodyPose[]): void {
  expect(a.length).toBe(b.length);
  a.forEach((p, k) => {
    for (const key of Object.keys(IDENTITY) as (keyof BodyPose)[]) {
      expect(Math.abs(p[key] - b[k][key])).toBeLessThanOrEqual(1e-9);
    }
  });
}

const lastSecond = (poses: BodyPose[]) => poses.slice(poses.length - 60).map((p) => p.offsetY);

/** Local minima below 0.01. */
const touchdowns = (ys: number[]) => ys.filter((y, k) => k > 0 && k < ys.length - 1 && y < 0.01 && y <= ys[k - 1] && y <= ys[k + 1]).length;

describe("BodyFeel hop (plan body-animation D3)", () => {
  test("B1: standing still on the ground keeps the identity pose", () => {
    for (const p of run(walk(60, [0, 0, 0]))) expect(p).toEqual(IDENTITY);
  });

  test("B2: walking at full speed hops up to HOP_HEIGHT, 2.5 times a second", () => {
    const poses = run(walk(120, [0, 0, -MAX_SPEED]));
    for (const p of poses) {
      expect(p.offsetY).toBeGreaterThanOrEqual(0);
      expect(p.offsetY).toBeLessThanOrEqual(HOP_HEIGHT);
    }
    const ys = lastSecond(poses);
    expect(Math.max(...ys)).toBeGreaterThan(0.09);
    expect(touchdowns(ys)).toBeGreaterThanOrEqual(2);
    expect(touchdowns(ys)).toBeLessThanOrEqual(3);
  });

  test("B3: at half speed the hop is half as high", () => {
    const peak = Math.max(...lastSecond(run(walk(120, [0, 0, -MAX_SPEED / 2]))));
    expect(peak).toBeGreaterThanOrEqual(0.04);
    expect(peak).toBeLessThanOrEqual(0.055);
  });
});

describe("BodyFeel lean (plan body-animation D4)", () => {
  test("B4: walking forward leans forward by MAX_LEAN", () => {
    const p = run(walk(60, [0, 0, -MAX_SPEED])).at(-1)!; // yaw 0 faces −z
    expect(Math.abs(p.forward - MAX_LEAN)).toBeLessThanOrEqual(MAX_LEAN * 0.01);
    expect(Math.abs(p.right)).toBeLessThan(1e-6);
  });

  test("B4: walking to the body's right leans right by MAX_LEAN", () => {
    const yaw = Math.PI / 2; // faces −x; its right is −z
    const p = run(walk(60, [0, 0, -MAX_SPEED], { yaw })).at(-1)!;
    expect(Math.abs(p.right - MAX_LEAN)).toBeLessThanOrEqual(MAX_LEAN * 0.01);
    expect(Math.abs(p.forward)).toBeLessThan(1e-6);
  });

  test("B4: the lean settles at the same value at 30 and 144 fps", () => {
    for (const fps of [30, 144]) {
      const p = run(walk(fps, [0, 0, -MAX_SPEED], { dt: 1000 / fps })).at(-1)!;
      expect(Math.abs(p.forward - MAX_LEAN)).toBeLessThanOrEqual(MAX_LEAN * 0.01);
    }
  });
});

describe("BodyFeel squash and stretch (plan body-animation D5)", () => {
  test("B5: rising at JUMP_SPEED stretches by MAX_STRETCH, keeping the volume; falling does not", () => {
    const feel = new BodyFeel();
    run(walk(10, [0, 0, 0]), feel);
    const rising = run(walk(6, [0, JUMP_SPEED, 0], { onGround: false }).slice(1), feel);
    for (const p of rising) {
      expect(Math.abs(p.scaleY - (1 + MAX_STRETCH))).toBeLessThanOrEqual(1e-9);
      expect(Math.abs(p.scaleXZ - 1 / Math.sqrt(1 + MAX_STRETCH))).toBeLessThanOrEqual(1e-9);
      expect(p.offsetY).toBe(0);
    }
    const top = walk(6, [0, JUMP_SPEED, 0])[5].pos;
    const falling = run(walk(5, [0, -3, 0], { from: top, onGround: false }).slice(1), feel);
    for (const p of falling) expect(p.scaleY).toBe(1);
  });

  /** A fall at `speed` m/s for 10 frames, then the landing frame; the feel and the landing pose. */
  function land(speed: number, feel = new BodyFeel()): { feel: BodyFeel; pose: BodyPose; at: Vec3 } {
    const fall = walk(11, [0, -speed, 0], { from: [0, 5, 0], onGround: false });
    run(fall, feel);
    const at = fall[10].pos;
    return { feel, pose: feel.update(at, 0, true, 1000 / 60), at };
  }

  test("B6: landing squashes by the fall speed, capped, and recovers in 150 ms", () => {
    const { feel, pose, at } = land(8);
    expect(Math.abs(pose.scaleY - (1 - MAX_SQUASH))).toBeLessThanOrEqual(1e-9);
    expect(Math.abs(feel.update(at, 0, true, SQUASH_RECOVERY_MS / 2).scaleY - 0.94)).toBeLessThanOrEqual(0.005);
    expect(feel.update(at, 0, true, SQUASH_RECOVERY_MS / 2).scaleY).toBe(1);
    expect(Math.abs(land(20).pose.scaleY - (1 - MAX_SQUASH))).toBeLessThanOrEqual(1e-9);
    expect(Math.abs(land(4).pose.scaleY - 0.94)).toBeLessThanOrEqual(1e-9);
  });

  test("B7: a jump clears a squash; a new landing replaces it", () => {
    const { feel, at } = land(8);
    run(walk(3, [0, 0, 0], { from: at }).slice(1), feel);
    const up = run(walk(3, [0, JUMP_SPEED, 0], { from: at, onGround: false }).slice(1), feel);
    expect(up.at(-1)!.scaleY).toBeGreaterThan(1);
    expect(Math.abs(land(4, feel).pose.scaleY - 0.94)).toBeLessThanOrEqual(1e-9);
  });

  test("D3: the hop restarts from the ground on landing (no mid-hop pop)", () => {
    for (const air of [5, 7, 9, 11]) {
      const ground = walk(60, [0, 0, -MAX_SPEED]);
      const flight = walk(air + 1, [0, 0, -MAX_SPEED], { from: ground[59].pos, onGround: false }).slice(1);
      const landing = { ...walk(air + 2, [0, 0, -MAX_SPEED], { from: ground[59].pos })[air + 1] };
      const p = run([...ground, ...flight, landing]).at(-1)!;
      expect(p.offsetY).toBeLessThan(0.015);
    }
  });

  test("B8: walking up a ramp neither stretches nor squashes", () => {
    for (const p of run(walk(60, [0, 2, -MAX_SPEED]))) expect(p.scaleY).toBe(1);
  });
});

describe("BodyFeel guards (plan body-animation D7, D8)", () => {
  test("B9: a teleport mid-walk changes nothing in the pose", () => {
    const plain = walk(60, [0, 0, -MAX_SPEED]);
    const jumped = plain.map((s, k) => (k < 30 ? s : { ...s, pos: [s.pos[0] + 5, s.pos[1] + 1, s.pos[2]] as Vec3 }));
    expectSamePoses(run(jumped), run(plain));
  });

  test("B10: a zero step keeps the pose, also first; moving while paused leaves no spike", () => {
    const fresh = new BodyFeel();
    expect(fresh.update([0, 0, 0], 0, true, 0)).toEqual(IDENTITY);
    const plain = walk(60, [0, 0, -MAX_SPEED]);
    const before = run(plain.slice(0, 30));
    const paused = Array.from({ length: 30 }, (_, k) => ({
      ...plain[29],
      pos: [plain[29].pos[0] + (1.5 * (k + 1)) / 30, 0, plain[29].pos[2]] as Vec3,
      dt: 0,
    }));
    const after = plain.slice(30).map((s) => ({ ...s, pos: [s.pos[0] + 1.5, 0, s.pos[2]] as Vec3 }));
    const poses = run([...plain.slice(0, 30), ...paused, ...after]);
    for (const p of poses.slice(30, 60)) expect(p).toEqual(before.at(-1));
    expectSamePoses([...poses.slice(0, 30), ...poses.slice(60)], run(plain));
  });

  test("B11: random motion stays finite and within the caps", () => {
    const rand = mulberry32(3);
    const feel = new BodyFeel();
    let pos: Vec3 = [0, 0, 0];
    let vel: Vec3 = [0, 0, 0];
    let yaw = 0;
    let onGround = true;
    for (let t = 0; t < 20_000; ) {
      const dt = [1000 / 30, 1000 / 60, 1000 / 144, 100, 0][Math.floor(rand() * 5)];
      t += dt || 1;
      if (rand() < 0.05) vel = [(rand() * 2 - 1) * 20, (rand() * 2 - 1) * 10, (rand() * 2 - 1) * 20];
      if (rand() < 0.05) onGround = !onGround;
      if (rand() < 0.1) yaw += rand() * 2 - 1;
      pos = [pos[0] + (vel[0] * dt) / 1000, pos[1] + (vel[1] * dt) / 1000, pos[2] + (vel[2] * dt) / 1000];
      if (rand() < 0.01) pos = [pos[0] + rand() * 10, pos[1], pos[2]];
      const p = feel.update(pos, yaw, onGround, dt);
      for (const v of Object.values(p)) expect(Number.isFinite(v)).toBe(true);
      expect(p.offsetY).toBeGreaterThanOrEqual(0);
      expect(p.offsetY).toBeLessThanOrEqual(HOP_HEIGHT);
      expect(Math.abs(p.forward)).toBeLessThanOrEqual(MAX_LEAN);
      expect(Math.abs(p.right)).toBeLessThanOrEqual(MAX_LEAN);
      expect(p.scaleY).toBeGreaterThanOrEqual(1 - MAX_SQUASH - 1e-12);
      expect(p.scaleY).toBeLessThanOrEqual(1 + MAX_STRETCH + 1e-12);
      expect(p.scaleXZ).toBeCloseTo(1 / Math.sqrt(p.scaleY), 12);
    }
  });

  test("B12: reset() forgets the motion", () => {
    const feel = new BodyFeel();
    run(walk(60, [0, 0, -MAX_SPEED]), feel);
    feel.reset();
    for (const p of run(walk(10, [0, 0, 0], { from: [3, 0, 3] }), feel)) expect(p).toEqual(IDENTITY);
  });
});

/** mulberry32: a small seeded generator, uniform in [0, 1). */
function mulberry32(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

describe("BodyFeel dust events (plan walk-dust D1)", () => {
  /** Run the steps, collecting each update's events. */
  const events = (steps: Step[], feel = new BodyFeel()) =>
    steps.map((s) => {
      const pose = feel.update(s.pos, s.yaw ?? 0, s.onGround ?? true, s.dt ?? 1000 / 60);
      return { pose, step: feel.lastStep, landing: feel.lastLanding };
    });

  test("W1: walking on the ground puffs every DUST_STEP_M walked, along the walk", () => {
    const out = events(walk(120, [MAX_SPEED, 0, 0]));
    const steps = out.filter((e) => e.step !== null);
    // ≈ 15.4 m in 2 s (the eased start loses ≈ 0.6 m): one puff per DUST_STEP_M of it.
    expect(DUST_STEP_M).toBe(0.6);
    expect(steps.length * DUST_STEP_M).toBeGreaterThanOrEqual(14.5);
    expect(steps.length * DUST_STEP_M).toBeLessThanOrEqual(16);
    for (const e of steps) {
      expect(Math.abs(e.step![0] - 1)).toBeLessThan(1e-3);
      expect(Math.abs(e.step![1])).toBeLessThan(1e-3);
    }
    expect(out.every((e) => e.landing === null)).toBe(true);
    expect(events(walk(120, [0, 0, 0])).every((e) => e.step === null)).toBe(true);
    expect(events(walk(60, [MAX_SPEED, 0, 0], { onGround: false })).every((e) => e.step === null)).toBe(true);
  });

  test("W2: at half speed, half the puffs", () => {
    const n = events(walk(120, [0, 0, -MAX_SPEED / 2])).filter((e) => e.step !== null).length;
    // ≈ 7.7 m walked.
    expect(n * DUST_STEP_M).toBeGreaterThanOrEqual(7);
    expect(n * DUST_STEP_M).toBeLessThanOrEqual(8.2);
  });

  /** A fall at `speed` for 10 frames, then 3 grounded frames; the events from the landing on. */
  const landing = (speed: number) => {
    const fall = walk(11, [0, -speed, 0], { from: [0, 5, 0], onGround: false });
    const at = fall[10].pos;
    return events([...fall, ...walk(3, [0, 0, 0], { from: at })]).slice(11);
  };

  test("W3: a landing reports its fall speed once, and is not a step; a small drop reports nothing", () => {
    const out = landing(8);
    expect(Math.abs(out[0].landing! - 8)).toBeLessThanOrEqual(1e-9);
    expect(out[0].step).toBeNull();
    expect(out.slice(1).every((e) => e.landing === null)).toBe(true);
    expect(landing(1.5).every((e) => e.landing === null)).toBe(true);
  });

  test("W4: a zero step reports nothing", () => {
    const feel = new BodyFeel();
    events(walk(30, [MAX_SPEED, 0, 0]), feel);
    const fall = walk(11, [0, -8, 0], { from: [0, 5, 0], onGround: false });
    events(fall, feel);
    feel.update(fall[10].pos, 0, true, 0);
    expect(feel.lastLanding).toBeNull();
    expect(feel.lastStep).toBeNull();
  });
});
