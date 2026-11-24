import { describe, expect, test } from "vitest";
import { StepTracker } from "./steps";

/** Feed samples `dt` ms apart: [x, z, onGround]; return the non-null events with their sample index. */
function run(samples: [number, number, boolean][], dt = 16): [number, string][] {
  const t = new StepTracker();
  const out: [number, string][] = [];
  samples.forEach(([x, z, g], i) => {
    const e = t.sample([x, 0, z], g, i * dt);
    if (e) out.push([i, e]);
  });
  return out;
}

/** `n` grounded samples walking along +x from `x0`, 0.1 m apart. */
const walk = (x0: number, n: number): [number, number, boolean][] => Array.from({ length: n }, (_, i) => [x0 + i * 0.1, 0, true]);

describe("StepTracker (plan game-audio D9)", () => {
  test("T1: a step every 2.2 m walked on the ground", () => {
    const events = run(walk(0, 51)); // 0 .. 5 m
    expect(events).toEqual([
      [22, "step"],
      [44, "step"],
    ]);
  });

  test("T2: landing after at least 0.15 s in the air, not after a hop between frames", () => {
    const air = (n: number): [number, number, boolean][] => Array.from({ length: n }, () => [0, 0, false]);
    // 16 ms apart: 19 airborne samples = 0.3 s; 6 = 0.096 s.
    expect(run([[0, 0, true], ...air(19), [0, 0, true]])).toEqual([[20, "land"]]);
    expect(run([[0, 0, true], ...air(6), [0, 0, true]])).toEqual([]);
  });

  test("T3: leaving the ground resets the stride", () => {
    const air: [number, number, boolean][] = Array.from({ length: 20 }, () => [2, 0, false]);
    const events = run([...walk(0, 21), ...air, ...walk(2, 21)]); // 2 m, jump, land, 2 m
    expect(events.map(([, e]) => e)).toEqual(["land"]);
  });

  test("T4: a jump of more than 3 m between samples is a teleport: nothing, and the stride starts there", () => {
    const events = run([[0, 0, true], ...walk(5, 23)]); // 5 m at once, then 2.2 m
    expect(events).toEqual([[23, "step"]]);
  });
});
