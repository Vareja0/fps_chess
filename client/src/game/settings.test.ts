import { describe, expect, test } from "vitest";
import { DEFAULT_SETTINGS, loadSettings, serializeSettings } from "./settings";

describe("loadSettings", () => {
  test("missing or corrupt JSON yields the defaults", () => {
    expect(loadSettings(null)).toEqual(DEFAULT_SETTINGS);
    expect(loadSettings("not json")).toEqual(DEFAULT_SETTINGS);
    expect(loadSettings("[1,2]")).toEqual(DEFAULT_SETTINGS);
  });

  test("wrong-typed fields fall back individually", () => {
    const loaded = loadSettings(
      JSON.stringify({ sensitivity: "high", invertY: "yes", fov: 90, volume: 10 }),
    );
    expect(loaded).toEqual({ sensitivity: DEFAULT_SETTINGS.sensitivity, invertY: false, fov: 90, volume: 10, theme: "crypt" });
  });

  test("out-of-range numbers are clamped into range", () => {
    expect(loadSettings(JSON.stringify({ sensitivity: 5, fov: 10, volume: -1 }))).toEqual({
      sensitivity: 2,
      invertY: false,
      fov: 60,
      volume: 0,
      theme: "crypt",
    });
  });

  test("serialize and load round-trip", () => {
    const settings = { sensitivity: 1.5, invertY: true, fov: 90, volume: 40, theme: "green" as const };
    expect(loadSettings(serializeSettings(settings))).toEqual(settings);
  });

  test("T5 the board theme: Crypt by default; a known id is kept, anything else is Crypt", () => {
    expect(DEFAULT_SETTINGS.theme).toBe("crypt");
    expect(loadSettings('{"theme":"green"}').theme).toBe("green");
    for (const bad of ['"x"', "3", "null"]) expect(loadSettings(`{"theme":${bad},"fov":90}`)).toMatchObject({ theme: "crypt", fov: 90 });
    expect(loadSettings('{"fov":90}').theme).toBe("crypt");
  });
});
