import { describe, expect, test } from "vitest";
import { cached } from "./cache";

describe("cached (plan render-performance D6)", () => {
  test("K1: one load per key", async () => {
    const calls: string[] = [];
    const get = cached(async (k: string) => (calls.push(k), k.toUpperCase()));
    expect(await Promise.all([get("a"), get("a"), get("b")])).toEqual(["A", "A", "B"]);
    expect(await get("a")).toBe("A");
    expect(calls).toEqual(["a", "b"]);
  });

  test("K2: a failed load is forgotten, so the next call tries again", async () => {
    let fail = true;
    let calls = 0;
    const get = cached(async (k: string) => {
      calls++;
      if (fail) throw new Error("404");
      return k;
    });
    await expect(get("a")).rejects.toThrow("404");
    fail = false;
    expect(await get("a")).toBe("a");
    expect(calls).toBe(2);
  });
});
