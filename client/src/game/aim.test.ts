import { expect, test } from "vitest";
import { aimDir, EYE_HEIGHT, gunSpot } from "./aim";

test("aim direction matches the server: yaw 0 looks down -z, pitch looks up", () => {
  const close = (a: number[], b: number[]) => a.forEach((v, i) => expect(v).toBeCloseTo(b[i], 6));
  close(aimDir(0, 0), [0, 0, -1]);
  close(aimDir(Math.PI, 0), [0, 0, 1]);
  close(aimDir(Math.PI / 2, 0), [-1, 0, 0]);
  close(aimDir(0, Math.PI / 2), [0, 1, 0]);
});

test("the gun spot is low and to the right of the eye", () => {
  const g = gunSpot([1, 0, 2], 0); // facing -z: right is +x
  expect(g[0]).toBeCloseTo(1.3, 6);
  expect(g[1]).toBeCloseTo(EYE_HEIGHT - 0.25, 6);
  expect(g[2]).toBeCloseTo(2, 6);
  const back = gunSpot([0, 0, 0], Math.PI); // facing +z: right is -x
  expect(back[0]).toBeCloseTo(-0.3, 6);
});
