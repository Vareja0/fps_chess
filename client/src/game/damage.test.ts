import { expect, test } from "vitest";
import { damageFlash } from "./damage";

test("flash strength grows with the health lost", () => {
  expect(damageFlash(100, 92)).toBeCloseTo(0.2, 6);
  expect(damageFlash(100, 82)).toBeCloseTo(0.45, 6);
  expect(damageFlash(100, 36)).toBe(1);
});

test("no flash without a loss or before the first snapshot", () => {
  expect(damageFlash(80, 80)).toBe(0);
  expect(damageFlash(null, 100)).toBe(0);
  expect(damageFlash(60, 100)).toBe(0);
});
