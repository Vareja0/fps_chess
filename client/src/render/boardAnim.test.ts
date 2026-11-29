import { describe, expect, test } from "vitest";
import { checkRock, LAND_MS, landSquash, liftArc, topple } from "./boardAnim";
import { SQUARE_SIZE } from "../net/protocol";

const DEG = Math.PI / 180;

describe("board animations (plan duel-board-animations D10)", () => {
  test("B1: a moved piece lifts in an arc over its slide, a knight higher, and is down at both ends", () => {
    expect(liftArc(0, false)).toBe(0);
    expect(liftArc(1, false)).toBeCloseTo(0, 9);
    expect(liftArc(0.5, false)).toBeCloseTo(0.3 * SQUARE_SIZE, 9);
    expect(liftArc(0.5, true)).toBeCloseTo(0.8 * SQUARE_SIZE, 9);
    expect(liftArc(0.25, true)).toBeLessThan(liftArc(0.5, true));
  });

  test("B2: it lands with a short squash that springs back", () => {
    expect(LAND_MS).toBe(60);
    expect(landSquash(0)).toBeCloseTo(0.85, 9);
    expect(landSquash(30)).toBeCloseTo(0.925, 9);
    expect(landSquash(LAND_MS)).toBe(1);
    expect(landSquash(500)).toBe(1);
  });

  test("B3: a king in check rocks +-8 degrees, 1.5 times a second", () => {
    expect(checkRock(0)).toBeCloseTo(0, 9);
    expect(checkRock(1000 / 6)).toBeCloseTo(8 * DEG, 9); // a quarter period
    expect(checkRock(1000 / 2)).toBeCloseTo(-8 * DEG, 9);
    expect(checkRock(1000 / 1.5)).toBeCloseTo(0, 9);
  });

  test("B4: a checkmated king (or a captured piece) topples over, speeding up, and stays down", () => {
    expect(topple(0, 600)).toBe(0);
    expect(topple(300, 600)).toBeCloseTo(Math.PI / 8, 9);
    expect(topple(600, 600)).toBeCloseTo(Math.PI / 2, 9);
    expect(topple(5000, 600)).toBeCloseTo(Math.PI / 2, 9);
  });
});
