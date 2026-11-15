import { describe, expect, test } from "vitest";
import { validateName } from "./name";

describe("validateName", () => {
  test("trims surrounding whitespace", () => {
    expect(validateName("  bob  ")).toEqual({ ok: true, name: "bob" });
  });

  test("accepts letters, numbers, space, underscore and dash", () => {
    expect(validateName("Player_One-2 3")).toEqual({ ok: true, name: "Player_One-2 3" });
  });

  test("accepts Unicode letters", () => {
    expect(validateName("José")).toEqual({ ok: true, name: "José" });
  });

  test("rejects an empty or all-space name", () => {
    expect(validateName("")).toEqual({ ok: false, error: "Name can't be empty" });
    expect(validateName("   ")).toEqual({ ok: false, error: "Name can't be empty" });
  });

  test("rejects more than 24 code points", () => {
    const name = "x".repeat(24);
    expect(validateName(name)).toEqual({ ok: true, name });
    expect(validateName(`${name}y`)).toEqual({
      ok: false,
      error: "Name must be at most 24 characters",
    });
  });

  test("rejects characters outside the guest charset", () => {
    expect(validateName("<b>")).toEqual({
      ok: false,
      error: "Only letters, numbers, spaces, _ and -",
    });
    expect(validateName("bob😀")).toEqual({
      ok: false,
      error: "Only letters, numbers, spaces, _ and -",
    });
  });
});
