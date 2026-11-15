import { expect, test } from "vitest";
import { SQUARE_SIZE } from "../net/protocol";

test("vitest runs and imports client modules", () => {
  expect(SQUARE_SIZE).toBe(4);
});
