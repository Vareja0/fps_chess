import { describe, expect, test } from "vitest";
import { CUES, RECIPES, layerLengthMs, type Cue } from "./cues";

const ALL: Cue[] = [
  "gunshot:pistol",
  "gunshot:shotgun",
  "gunshot:smg",
  "gunshot:assault_rifle",
  "gunshot:heavy",
  "reload",
  "hitMarker",
  "hurt",
  "step",
  "land",
  "jump",
  "trait:charge",
  "trait:double_jump",
  "trait:diagonal_dash",
  "trait:sprint",
  "trait:dash",
  "trait:blink",
  "countdownTick",
  "fight",
  "duelWon",
  "duelLost",
  "move",
  "capture",
  "check",
  "lowTime",
  "matchWon",
  "matchLost",
  "matchDrawn",
  "matchFound",
  "click",
];
const GUNSHOTS = ALL.filter((c) => c.startsWith("gunshot:"));

describe("sound cue recipes (plan game-audio D1, D2)", () => {
  test("C1: every cue has a recipe of one to three layers, at most 1.5 s, a gunshot at most 0.6 s", () => {
    expect([...CUES].sort()).toEqual([...ALL].sort());
    for (const cue of ALL) {
      const r = RECIPES[cue];
      expect(r.length, cue).toBeGreaterThanOrEqual(1);
      expect(r.length, cue).toBeLessThanOrEqual(3);
      const longest = Math.max(...r.map(layerLengthMs));
      expect(longest, cue).toBeLessThanOrEqual(cue.startsWith("gunshot:") ? 600 : 1500);
      // An exponential ramp cannot start or end at 0, and a zero attack would skip the peak (engine envelopes).
      for (const l of r) {
        expect(l.gain, cue).toBeGreaterThan(0);
        expect(l.attackMs, cue).toBeGreaterThan(0);
        expect(Math.min(l.source.from, l.source.to), cue).toBeGreaterThan(0);
        // Noise layers read one shared 1 s buffer, not looped.
        if (l.source.type === "noise") expect(l.attackMs + l.decayMs, cue).toBeLessThanOrEqual(1000);
      }
    }
  });

  test("C2: the five gunshots differ pairwise and each has a noise layer", () => {
    for (const g of GUNSHOTS) expect(RECIPES[g].some((l) => l.source.type === "noise"), g).toBe(true);
    for (const a of GUNSHOTS) for (const b of GUNSHOTS) if (a < b) expect(RECIPES[a], `${a} vs ${b}`).not.toEqual(RECIPES[b]);
  });
});
