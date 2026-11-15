import { describe, expect, test } from "vitest";
import { nextRejoinAttempt, REJOIN_WINDOW_MS } from "./rejoin";

describe("nextRejoinAttempt", () => {
  test("retries a second later while the grace window is open", () => {
    expect(nextRejoinAttempt(10_000, 10_000)).toBe(11_000);
    expect(nextRejoinAttempt(10_000, 24_999)).toBe(25_999);
  });
  test("gives up once the window has passed", () => {
    expect(REJOIN_WINDOW_MS).toBe(15_000);
    expect(nextRejoinAttempt(10_000, 25_000)).toBeNull();
  });
});
