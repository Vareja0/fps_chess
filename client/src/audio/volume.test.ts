import { expect, test } from "vitest";
import { masterGain } from "./volume";

test("V1: the master gain follows the slider on a squared curve, clamped (plan game-audio D4)", () => {
  expect(masterGain(0)).toBe(0);
  expect(masterGain(50)).toBeCloseTo(0.25, 10);
  expect(masterGain(100)).toBe(1);
  expect(masterGain(-5)).toBe(0);
  expect(masterGain(140)).toBe(1);
});
