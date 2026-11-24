import { readFileSync } from "node:fs";
import { describe, expect, test } from "vitest";
import * as THREE from "three";
import { aimDir, cameraSpaceToWorld, SHOTGUN_PELLETS, SHOTGUN_SPREAD_DEG, shotgunPattern } from "./aim";

test("aim direction matches the server: yaw 0 looks down -z, pitch looks up", () => {
  const close = (a: number[], b: number[]) => a.forEach((v, i) => expect(v).toBeCloseTo(b[i], 6));
  close(aimDir(0, 0), [0, 0, -1]);
  close(aimDir(Math.PI, 0), [0, 0, 1]);
  close(aimDir(Math.PI / 2, 0), [-1, 0, 0]);
  close(aimDir(0, Math.PI / 2), [0, 1, 0]);
});

test("camera-space points rotate like the camera (YXZ: yaw, pitch, roll)", () => {
  // The implementation is hand-rolled; three.js applies the same maths.
  const cases: [number, number, number, number[]][] = [
    [0, 0, 0, [0.25, -0.2, -0.6]],
    [Math.PI / 2, 0, 0, [0, 0, -1]],
    [0.3, -0.2, 0.1, [0.25, -0.2, -0.6]],
    [-2.2, 0.6, -0.35, [0.4, 0.1, -0.2]],
    [1.0, 0.45, Math.PI / 2, [-0.15, 0.3, -0.5]],
  ];
  for (const [yaw, pitch, roll, point] of cases) {
    const expected = new THREE.Vector3(...point).applyEuler(new THREE.Euler(pitch, yaw, roll, "YXZ"));
    const got = cameraSpaceToWorld(yaw, pitch, roll, point as [number, number, number]);
    got.forEach((v, i) => expect(v).toBeCloseTo(expected.toArray()[i], 6));
  }
  // Forward maps to the aim direction.
  cameraSpaceToWorld(1.1, 0.25, 0, [0, 0, -1]).forEach((v, i) => expect(v).toBeCloseTo(aimDir(1.1, 0.25)[i], 6));
});

test("zero rotation leaves a camera-space point as is", () => {
  expect(cameraSpaceToWorld(0, 0, 0, [0.3, -0.25, -0.6])).toEqual([0.3, -0.25, -0.6]);
});

describe("shotgun pattern mirror (plan bullet-effects D4)", () => {
  const fixture: { aims: { yaw: number; pitch: number; dirs: [number, number, number][] }[] } = JSON.parse(
    readFileSync(new URL("../../../shared/weapons/shotgun_pattern.json", import.meta.url), "utf8"),
  );
  const angle = (a: number[], b: number[]) => Math.acos(Math.min(1, a[0] * b[0] + a[1] * b[1] + a[2] * b[2]));

  test("P1: a centre pellet along the aim, then seven at the spread angle around it, the first towards up", () => {
    const [yaw, pitch] = [0.3, 0.2];
    const dirs = shotgunPattern(yaw, pitch);
    expect(dirs).toHaveLength(SHOTGUN_PELLETS);
    expect(angle(dirs[0], aimDir(yaw, pitch))).toBeLessThan(1e-6);
    for (const d of dirs.slice(1)) expect(angle(d, aimDir(yaw, pitch))).toBeCloseTo((SHOTGUN_SPREAD_DEG * Math.PI) / 180, 4);
    const up = aimDir(yaw, pitch + Math.PI / 2);
    expect(dirs[1][0] * up[0] + dirs[1][1] * up[1] + dirs[1][2] * up[2]).toBeGreaterThan(0);
  });

  test("P2: the server's directions (the shared fixture), within 1e-5", () => {
    expect(fixture.aims).toHaveLength(3);
    for (const { yaw, pitch, dirs } of fixture.aims) {
      const mine = shotgunPattern(yaw, pitch);
      dirs.forEach((d, k) => d.forEach((v, i) => expect(Math.abs(mine[k][i] - v), `${yaw},${pitch} pellet ${k}`).toBeLessThan(1e-5)));
    }
  });
});
