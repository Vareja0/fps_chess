import { describe, expect, test } from "vitest";
import type { WeaponView } from "../net/protocol";
import { WeaponModel } from "./weapon";

const pistol: WeaponView = { kind: "pistol", interval_ticks: 12, magazine: 8, reload_ticks: 45 };

/** Client ticks (1-based) on which `w` fires over `n` ticks of `fire`. */
function firing(w: WeaponModel, n: number, fire = true): number[] {
  const out: number[] = [];
  for (let t = 1; t <= n; t++) if (w.step(fire, false)) out.push(t);
  return out;
}

describe("WeaponModel", () => {
  test("fires at the weapon's rate, empties the magazine, reloads, resumes", () => {
    const w = new WeaponModel(pistol);
    expect(firing(w, 85)).toEqual([1, 13, 25, 37, 49, 61, 73, 85]);
    expect([w.ammo, w.reloading]).toEqual([0, true]);
    expect(firing(w, 44)).toEqual([]); // ticks 86..129
    expect(w.step(true, false)).toBe(true); // tick 130
    expect([w.ammo, w.reloading]).toEqual([7, false]);
  });

  test("a reload request refills a used magazine and blocks that tick's shot", () => {
    const w = new WeaponModel(pistol);
    w.step(true, false);
    expect(w.step(true, true)).toBe(false);
    expect(w.reloading).toBe(true);
    expect(firing(w, 44)).toEqual([]);
    expect(w.step(true, false)).toBe(true);
    expect(w.ammo).toBe(7);
  });

  test("a reload request with a full magazine does nothing", () => {
    const w = new WeaponModel(pistol);
    w.step(false, true);
    expect([w.ammo, w.reloading]).toEqual([8, false]);
  });

  test("the server's ammo and reload state win", () => {
    const w = new WeaponModel(pistol);
    w.sync(3, false);
    expect(w.ammo).toBe(3);
    w.sync(0, true);
    expect(w.reloading).toBe(true);
    expect(firing(w, 44)).toEqual([]);
    expect(w.step(true, false)).toBe(true); // the local countdown of 45 ended
    w.sync(5, false);
    expect([w.ammo, w.reloading]).toEqual([5, false]);
  });

  test("a reload the server already reports does not restart the local countdown", () => {
    const w = new WeaponModel(pistol);
    w.step(true, true); // tick 1 fires, no reload (ammo 7 after the pull)
    w.step(false, true); // tick 2: reload until 47
    for (let i = 0; i < 20; i++) w.step(false, false);
    w.sync(7, true); // late snapshot: still reloading
    expect(firing(w, 24)).toEqual([]); // ticks 23..46
    expect(w.step(true, false)).toBe(true); // tick 47: done, not 22 + 45
  });

  test("the server ending a reload ends the local one", () => {
    const w = new WeaponModel(pistol);
    w.sync(0, true);
    w.sync(8, false);
    expect([w.ammo, w.reloading]).toEqual([8, false]);
    expect(w.step(true, false)).toBe(true);
  });

  test("reloadProgress: null when not reloading, 0 at the start, climbs to the end", () => {
    const w = new WeaponModel(pistol); // reload_ticks 45
    expect(w.reloadProgress).toBeNull();
    w.step(true, false); // tick 1: fires (ammo 7)
    w.step(false, true); // tick 2: reload until 47
    expect(w.reloadProgress).toBeCloseTo(0, 5);
    for (let i = 0; i < 43; i++) w.step(false, false); // tick 45
    expect(w.reloadProgress).toBeCloseTo(43 / 45, 5);
    w.step(false, false); // tick 46
    expect(w.reloadProgress).toBeCloseTo(44 / 45, 5);
    w.step(false, false); // tick 47: reload completes
    expect(w.reloadProgress).toBeNull();
    expect(w.ammo).toBe(pistol.magazine);
  });
});

