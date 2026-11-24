import { describe, expect, test } from "vitest";
import type { EntityState } from "../net/protocol";
import { TICK_DT, TICK_RATE_HZ } from "../net/protocol";
import { INITIAL_DELAY_MS, Interpolator, MAX_DELAY_MS, MIN_DELAY_MS, SLEW_MS_PER_S } from "./interpolation";

const TICK_MS = TICK_DT * 1000;

const entity = (id: number, x: number): EntityState => ({
  id,
  kind: { type: "player", name: "n", health: 100, ammo: 8, reloading: false },
  pos: [x, 0, 0],
  vel: [0, 0, 0],
  on_ground: true,
  ability: { cooldown: 0, active: 0, dir: [0, 0], air_jump_used: false, held: false },
  yaw: 0,
  pose: { hop: 0, forward: 0, right: 0, squash: 0 },
});

/** The tick at `sec` seconds: the tests count in time (plan tick-60 D4). */
const at = (sec: number) => Math.round(sec * TICK_RATE_HZ);

/** Snapshot `tick` arriving on time: 1000 ms + the tick's place on the timeline. */
const onTime = (tick: number) => 1000 + tick * TICK_MS;

describe("Interpolator view tick (plan adaptive-interpolation I6)", () => {
  // Each assertion samples a fresh interpolator once, so the delay is the
  // initial 100 ms (no slewing on a first sample).
  const twoSnapshots = () => {
    const i = new Interpolator();
    i.push([entity(1, 0)], 10, onTime(10));
    i.push([entity(1, 3)], 13, onTime(13));
    return i;
  };

  test("between two snapshots: the floor of the lerped tick", () => {
    const s = twoSnapshots().sample(onTime(11.5) + 100);
    expect(s.entities).toHaveLength(1);
    expect(s.entities[0].pos[0]).toBeCloseTo(1.5, 5);
    expect(s.tick).toBe(11);
  });

  test("at or after the newest snapshot: the newest tick", () => {
    expect(twoSnapshots().sample(onTime(20) + 100).tick).toBe(13);
    expect(twoSnapshots().sample(onTime(13) + 100).tick).toBe(13);
  });

  test("earlier than the first snapshot: the first tick", () => {
    const s = twoSnapshots().sample(onTime(5) + 100);
    expect(s.tick).toBe(10);
    expect(s.entities[0].pos[0]).toBe(0);
  });

  test("one snapshot: its tick", () => {
    const i = new Interpolator();
    i.push([entity(1, 0)], 7, onTime(7));
    expect(i.sample(onTime(50)).tick).toBe(7);
  });

  test("empty buffer: no entities, tick 0", () => {
    expect(new Interpolator().sample(1000)).toEqual({ entities: [], tick: 0 });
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

interface Frame {
  now: number;
  x: number;
  tick: number;
  delayMs: number;
  renderOffsetMs: number;
  newest: number;
}

/**
 * The plan's driver: frames every 16 ms from 1000 ms to `until`; snapshot n
 * (tick n, an entity at x = n) is due at `arrivals[n]`; before each frame's
 * sample every due snapshot is pushed with its arrival time.
 */
function drive(i: Interpolator, arrivals: { tick: number; at: number }[], until: number): Frame[] {
  const frames: Frame[] = [];
  let next = 0;
  let newest = -1;
  for (let now = 1000; now <= until; now += 16) {
    while (next < arrivals.length && arrivals[next].at <= now) {
      const { tick, at } = arrivals[next++];
      i.push([entity(1, tick)], tick, at);
      newest = tick;
    }
    const s = i.sample(now);
    if (newest < 0) continue;
    frames.push({
      now,
      x: s.entities[0].pos[0],
      tick: s.tick,
      delayMs: i.delayMs,
      renderOffsetMs: i.renderOffsetMs,
      newest,
    });
  }
  return frames;
}

/** Ticks 1..=`last`, each at its nominal time + `lateness(n)`, kept in order (TCP). */
function arrivals(last: number, lateness: (n: number) => number, first = 1): { tick: number; at: number }[] {
  const out: { tick: number; at: number }[] = [];
  let prev = -Infinity;
  for (let n = first; n <= last; n++) {
    prev = Math.max(prev, onTime(n) + lateness(n));
    out.push({ tick: n, at: prev });
  }
  return out;
}

/** I2's arrivals: on time for 3 s, then jitter uniform in [0, 60] ms for 10 s. */
function jittery(): { tick: number; at: number }[] {
  const rand = mulberry32(7);
  return arrivals(at(13), (n) => (n <= at(3) ? 0 : rand() * 60));
}

describe("Interpolator timeline (plan adaptive-interpolation I3)", () => {
  test("a constant-speed entity is drawn at a constant speed despite jittery arrivals", () => {
    const frames = drive(new Interpolator(), jittery(), onTime(at(13)));
    const from = onTime(1) + 1000;
    const step = 16 / TICK_MS;
    let checked = 0;
    for (let k = 1; k < frames.length; k++) {
      const [p, f] = [frames[k - 1], frames[k]];
      if (p.now < from) continue;
      expect(f.x).toBeGreaterThanOrEqual(p.x);
      expect(f.tick).toBeLessThanOrEqual(f.newest);
      const r = (q: Frame) => (q.now - q.renderOffsetMs) / TICK_MS;
      if (r(p) <= p.newest && r(f) <= f.newest) {
        expect(Math.abs(f.x - p.x - step)).toBeLessThanOrEqual(step * 0.03);
        checked++;
      }
    }
    expect(checked).toBeGreaterThan(400);
  });
});

describe("Interpolator adaptive delay (plan adaptive-interpolation I1, I2, I4, I8, I9)", () => {
  const MAX_STEP = (SLEW_MS_PER_S * 16) / 1000 + 1e-9;
  const maxRenderOffsetStep = (frames: Frame[]) =>
    Math.max(...frames.slice(1).map((f, k) => Math.abs(f.renderOffsetMs - frames[k].renderOffsetMs)));

  test("I1: on-time arrivals settle at the 50 ms floor, eased by time", () => {
    const frames = drive(new Interpolator(), arrivals(at(6), () => 0), onTime(at(6)));
    const from = onTime(1) + 4000;
    for (const f of frames.filter((f) => f.now >= from)) {
      expect(Math.abs(f.delayMs - MIN_DELAY_MS)).toBeLessThanOrEqual(0.5 + 1e-9);
    }
    expect(maxRenderOffsetStep(frames)).toBeLessThanOrEqual(MAX_STEP); // I4
  });

  test("I2: jitter raises the delay off the floor, within the clamp", () => {
    const frames = drive(new Interpolator(), jittery(), onTime(at(13)));
    const from = onTime(1) + 8000;
    for (const f of frames.filter((f) => f.now >= from)) {
      expect(f.delayMs).toBeGreaterThanOrEqual(70);
      expect(f.delayMs).toBeLessThanOrEqual(MAX_DELAY_MS);
    }
    expect(maxRenderOffsetStep(frames)).toBeLessThanOrEqual(MAX_STEP); // I4
  });

  test("I8: after a stall, the backlog's burst snaps the delay back within the clamp", () => {
    const stalled = [
      ...arrivals(at(2), () => 0),
      ...Array.from({ length: at(5) }, (_, k) => ({ tick: at(2) + 1 + k, at: onTime(at(7)) + 5000 })),
    ];
    const frames = drive(new Interpolator(), stalled, onTime(at(7)) + 5000 + 3 * 16);
    const after = frames.filter((f) => f.now >= onTime(at(7)) + 5000);
    expect(after.length).toBeGreaterThan(0);
    expect(after.at(-1)!.delayMs).toBeLessThanOrEqual(MAX_DELAY_MS);
  });

  test("I9: the time step is never negative and at most 100 ms", () => {
    const i = new Interpolator();
    const frames = drive(i, arrivals(at(0.5), () => 0), onTime(at(0.5)));
    const now = frames.at(-1)!.now;
    expect(i.delayMs).toBeGreaterThan(MIN_DELAY_MS + 5); // still easing 100 → 50
    const before = i.renderOffsetMs;
    i.sample(now - 50);
    expect(i.renderOffsetMs).toBe(before);
    i.sample(now + 10_000);
    expect(before - i.renderOffsetMs).toBeCloseTo(SLEW_MS_PER_S * 0.1, 9);
  });
});

describe("Interpolator reset (plan adaptive-interpolation I5, I7)", () => {
  test("I5: a 5 s pause restarts the timeline and drawing follows it", () => {
    const paused = [...arrivals(at(2), () => 0), ...arrivals(at(4), () => 5000, at(2) + 1)];
    const i = new Interpolator();
    const frames = drive(i, paused, onTime(at(4)) + 5000);
    const resumed = frames.find((f) => f.newest >= at(2) + 1)!;
    expect(resumed.delayMs).toBe(INITIAL_DELAY_MS);
    const later = frames.find((f) => f.now >= resumed.now + 1000)!;
    expect(later.tick).toBeGreaterThanOrEqual(later.newest - 6);
  });

  test("I7: clear() forgets the timeline", () => {
    const i = new Interpolator();
    drive(i, arrivals(60, () => 0), onTime(60));
    i.clear();
    expect(i.delayMs).toBe(INITIAL_DELAY_MS);
    expect(i.sample(5000)).toEqual({ entities: [], tick: 0 });
  });
});

describe("Interpolator review guards", () => {
  test("hysteresis: a settled offset ignores a target move of 5 ms or less", () => {
    // On time for 6 s (settles at 50), then 3 ms late for good: once the window
    // rolls, base rises by 3 ms; the render offset must not hunt after it.
    const i = new Interpolator();
    const frames = drive(i, arrivals(at(12), (n) => (n <= at(6) ? 0 : 3)), onTime(at(12)));
    const settled = frames.filter((f) => f.now >= onTime(1) + 4000);
    expect(new Set(settled.map((f) => f.renderOffsetMs)).size).toBe(1);
  });

  test("heavy jitter clamps the target at 150 ms and the drawing never runs backwards", () => {
    // The target is clamped; the delay in use eases after `base` drops, so it
    // may sit briefly above it. Over the last 5 s it holds at the clamp.
    const rand = mulberry32(11);
    const frames = drive(new Interpolator(), arrivals(at(10), () => rand() * 200), onTime(at(10)));
    const last = frames.filter((f) => f.now >= onTime(at(10)) - 5000).map((f) => f.delayMs);
    const median = [...last].sort((a, b) => a - b)[Math.floor(last.length / 2)];
    expect(Math.abs(median - MAX_DELAY_MS)).toBeLessThanOrEqual(5);
    // Brief excursions above the clamp, while a base drop eases out, stay small.
    expect(Math.max(...last)).toBeLessThanOrEqual(MAX_DELAY_MS + 30);
    for (let k = 1; k < frames.length; k++) {
      expect(frames[k].x).toBeGreaterThanOrEqual(frames[k - 1].x);
      expect(frames[k].tick).toBeLessThanOrEqual(frames[k].newest);
    }
  });

  test("a reset keeps the snapshots: right after a pause the drawing resumes from before it", () => {
    const resume = at(2) + 1;
    const paused = [...arrivals(at(2), () => 0), { tick: resume, at: onTime(resume) + 5000 }];
    const frames = drive(new Interpolator(), paused, onTime(resume) + 5000 + 16);
    const resumed = frames.at(-1)!;
    expect(resumed.newest).toBe(resume);
    // 100 ms behind the resumed tick: still the pre-pause snapshots.
    const behind = resume - 100 / TICK_MS;
    expect(resumed.x).toBeGreaterThan(behind - 1);
    expect(resumed.x).toBeLessThan(behind + 1);
  });
});

test("C2: the body pose is blended between snapshots like the position (plan hitbox-pose D7)", () => {
  const i = new Interpolator();
  const posed = (x: number, hop: number, forward: number): EntityState => ({ ...entity(1, x), pose: { hop, forward, right: 0, squash: -10 } });
  i.push([posed(0, 0, 0)], 10, onTime(10));
  i.push([posed(3, 200, 100)], 13, onTime(13));
  const halfway = i.sample(onTime(11.5) + 100).entities[0];
  expect(halfway.pos[0]).toBeCloseTo(1.5, 6);
  const { hop, forward, right, squash } = halfway.pose;
  expect([hop, forward, right, squash].map((v) => +v.toFixed(6))).toEqual([100, 50, 0, -10]);
});
