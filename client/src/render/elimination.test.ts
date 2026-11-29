import { describe, expect, test } from "vitest";
import { FADE_IN_MS, fadeIn, OUTRO_MS, outroFrame } from "./elimination";

describe("elimination and duel outro (plan duel-board-animations D5, D6)", () => {
  test("E1: you win: the opponent topples over in 0.3 s, then sinks; your view stays put", () => {
    expect(outroFrame(0, true)).toMatchObject({ topple: 0, sink: 0, hop: 0, camRoll: 0, camDrop: 0, fade: 0 });
    const mid = outroFrame(150, true);
    expect(mid.topple).toBeGreaterThan(0);
    expect(mid.topple).toBeLessThan(Math.PI / 4); // falling speeds up
    expect(outroFrame(300, true).topple).toBeCloseTo(Math.PI / 2, 6);
    expect(outroFrame(OUTRO_MS, true).topple).toBeCloseTo(Math.PI / 2, 6);
    expect(outroFrame(250, true).sink).toBe(0);
    expect(outroFrame(OUTRO_MS, true).sink).toBeCloseTo(0.3, 6);
    expect(outroFrame(OUTRO_MS, true).camRoll).toBe(0);
  });

  test("E2: you lose: your view rolls and drops to the floor while the opponent hops once", () => {
    const end = outroFrame(OUTRO_MS, false);
    expect(end.camRoll).toBeCloseTo(0.5, 6);
    expect(end.camDrop).toBeCloseTo(1.3, 6);
    expect(end.topple).toBe(0);
    expect(outroFrame(150, false).hop).toBeCloseTo(0.25, 6); // the top of the hop
    expect(outroFrame(0, false).hop).toBe(0);
    expect(outroFrame(300, false).hop).toBeCloseTo(0, 6);
  });

  test("E3: the screen fades out over the outro's last 250 ms, then the board fades in", () => {
    expect(outroFrame(150, true).fade).toBe(0);
    expect(outroFrame(275, true).fade).toBeCloseTo(0.5, 6);
    expect(outroFrame(OUTRO_MS, true).fade).toBe(1);
    expect(outroFrame(OUTRO_MS + 100, true).fade).toBe(1); // clamped
    expect(fadeIn(0)).toBe(1);
    expect(fadeIn(FADE_IN_MS / 2)).toBeCloseTo(0.5, 6);
    expect(fadeIn(FADE_IN_MS)).toBe(0);
    expect(fadeIn(FADE_IN_MS * 3)).toBe(0);
  });
});

describe("duel intro (plan duel-board-animations D7)", () => {
  test("O1: the board camera swoops toward the capture over 0.5 s, eased, and the screen fades out over its last 200 ms", async () => {
    const { INTRO_MS, introFrame } = await import("./elimination");
    expect(INTRO_MS).toBe(500);
    expect(introFrame(0)).toEqual({ swoop: 0, fade: 0 });
    expect(introFrame(250).swoop).toBeCloseTo(0.5, 9);
    expect(introFrame(300).fade).toBe(0);
    expect(introFrame(400).fade).toBeCloseTo(0.5, 9);
    expect(introFrame(INTRO_MS)).toEqual({ swoop: 1, fade: 1 });
    expect(introFrame(INTRO_MS * 2)).toEqual({ swoop: 1, fade: 1 });
  });

  test("O2: the intro fits well inside the duel countdown", async () => {
    const { INTRO_MS } = await import("./elimination");
    expect(INTRO_MS + FADE_IN_MS).toBeLessThan(3000);
  });
});
