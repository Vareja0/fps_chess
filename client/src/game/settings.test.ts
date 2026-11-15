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
    expect(loaded).toEqual({ sensitivity: DEFAULT_SETTINGS.sensitivity, invertY: false, fov: 90, volume: 10 });
  });

  test("out-of-range numbers are clamped into range", () => {
    expect(loadSettings(JSON.stringify({ sensitivity: 5, fov: 10, volume: -1 }))).toEqual({
      sensitivity: 2,
      invertY: false,
      fov: 60,
      volume: 0,
    });
  });

  test("serialize and load round-trip", () => {
    const settings = { sensitivity: 1.5, invertY: true, fov: 90, volume: 40 };
    expect(loadSettings(serializeSettings(settings))).toEqual(settings);
  });
});
