import { expect, test } from "vitest";
import { TICK_DT } from "../net/protocol";
import { advance } from "./fixedStep";

test("one tick and half of the next after 50 ms", () => {
  const r = advance(0, 50);
  expect(r.ticks).toBe(1);
  expect(r.acc).toBeCloseTo(0.05 - TICK_DT, 9);
  expect(r.alpha).toBeCloseTo(0.5, 6);
});

test("no tick yet after 10 ms", () => {
  const r = advance(0, 10);
  expect(r.ticks).toBe(0);
  expect(r.alpha).toBeCloseTo(0.3, 6);
});

test("a long stall counts as at most 250 ms", () => {
  const r = advance(0, 1000);
  expect(r.ticks).toBe(7);
  expect(r.alpha).toBeCloseTo(0.5, 6);
});

test("a clock going back adds nothing", () => {
  const r = advance(0.01, -5);
  expect(r.ticks).toBe(0);
  expect(r.acc).toBe(0.01);
});

test("alpha stays in [0, 1] and acc below one tick", () => {
  let acc = 0;
  for (const ms of [0, 1, 7, 16.7, 33.3, 33.34, 40, 100, 250, 500]) {
    const r = advance(acc, ms);
    expect(r.alpha).toBeGreaterThanOrEqual(0);
    expect(r.alpha).toBeLessThanOrEqual(1);
    expect(r.acc).toBeLessThan(TICK_DT);
    acc = r.acc;
  }
});

test("a leftover a hair under one tick never gives alpha above 1", () => {
  const r = advance(TICK_DT - 1e-12, 0);
  expect(r.ticks + r.alpha).toBeGreaterThan(0.99);
  expect(r.alpha).toBeLessThanOrEqual(1);
});

test("exactly one tick of time runs one tick or nearly one, never two", () => {
  const r = advance(0, 1000 / 30);
  expect(r.ticks).toBeLessThanOrEqual(1);
  expect(r.ticks + r.alpha).toBeCloseTo(1, 6);
});
