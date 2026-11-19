import { describe, expect, test } from "vitest";
import type { EntityState } from "../net/protocol";
import { TICK_DT } from "../net/protocol";
import { Interpolator } from "./interpolation";

const TICK_MS = TICK_DT * 1000;

const entity = (id: number, x: number): EntityState => ({
  id,
  kind: { type: "player", name: "n", health: 100, ammo: 8, reloading: false },
  pos: [x, 0, 0],
  vel: [0, 0, 0],
  on_ground: true,
  ability: { cooldown: 0, active: 0, dir: [0, 0], air_jump_used: false, held: false },
  yaw: 0,
});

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
  return arrivals(390, (n) => (n <= 90 ? 0 : rand() * 60));
}

describe("Interpolator timeline (plan adaptive-interpolation I3)", () => {
  test("a constant-speed entity is drawn at a constant speed despite jittery arrivals", () => {
    const frames = drive(new Interpolator(), jittery(), onTime(390));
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
