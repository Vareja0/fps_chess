import { expect, test } from "vitest";
import { Latch } from "./latch";

test("a press is taken once", () => {
  const l = new Latch();
  l.press();
  expect([l.take(), l.take(), l.take(), l.take(), l.take()]).toEqual([true, false, false, false, false]);
});
