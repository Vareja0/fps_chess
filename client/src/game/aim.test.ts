import { expect, test } from "vitest";
import { aimDir } from "./aim";

test("aim direction matches the server: yaw 0 looks down -z, pitch looks up", () => {
  const close = (a: number[], b: number[]) => a.forEach((v, i) => expect(v).toBeCloseTo(b[i], 6));
  close(aimDir(0, 0), [0, 0, -1]);
  close(aimDir(Math.PI, 0), [0, 0, 1]);
  close(aimDir(Math.PI / 2, 0), [-1, 0, 0]);
  close(aimDir(0, Math.PI / 2), [0, 1, 0]);
});
