import { expect, test } from "vitest";
import { keyStorage } from "./keyStorage";

/** A Storage-shaped map. */
function memory(): Storage {
  const m = new Map<string, string>();
  return {
    getItem: (k) => m.get(k) ?? null,
    setItem: (k, v) => void m.set(k, v),
    removeItem: (k) => void m.delete(k),
    clear: () => m.clear(),
    key: () => null,
    get length() {
      return m.size;
    },
  };
}

test("reads, writes and clears one key", () => {
  const store = memory();
  const s = keyStorage(() => store, "k");
  expect(s.get()).toBeNull();
  s.set("v");
  expect(s.get()).toBe("v");
  s.set(null);
  expect(s.get()).toBeNull();
});

test("blocked storage reads as empty and swallows writes", () => {
  const s = keyStorage(() => {
    throw new DOMException("blocked", "SecurityError");
  }, "k");
  expect(s.get()).toBeNull();
  expect(() => s.set("v")).not.toThrow();
});
