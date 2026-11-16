import { expect, test } from "vitest";
import * as THREE from "three";
import { aimDir, cameraSpaceToWorld } from "./aim";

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
