import { describe, expect, test } from "vitest";
import { DEFAULT_SETTINGS, loadSettings, serializeSettings } from "./settings";
import { DEFAULT_KEYS } from "./keyBindings";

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
    expect(loaded).toEqual({ sensitivity: DEFAULT_SETTINGS.sensitivity, invertY: false, fov: 90, volume: 10, theme: "crypt", bindings: DEFAULT_KEYS, language: null });
  });

  test("out-of-range numbers are clamped into range", () => {
    expect(loadSettings(JSON.stringify({ sensitivity: 5, fov: 10, volume: -1 }))).toEqual({
      sensitivity: 2,
      invertY: false,
      fov: 60,
      volume: 0,
      theme: "crypt",
      bindings: DEFAULT_KEYS,
      language: null,
    });
  });

  test("serialize and load round-trip", () => {
    const settings = { sensitivity: 1.5, invertY: true, fov: 90, volume: 40, theme: "green" as const, bindings: { ...DEFAULT_KEYS, reload: "KeyE" }, language: "pt-BR" as const };
    expect(loadSettings(serializeSettings(settings))).toEqual(settings);
  });

  test("T5 the board theme: Crypt by default; a known id is kept, anything else is Crypt", () => {
    expect(DEFAULT_SETTINGS.theme).toBe("crypt");
    expect(loadSettings('{"theme":"green"}').theme).toBe("green");
    for (const bad of ['"x"', "3", "null"]) expect(loadSettings(`{"theme":${bad},"fov":90}`)).toMatchObject({ theme: "crypt", fov: 90 });
    expect(loadSettings('{"fov":90}').theme).toBe("crypt");
  });
});

describe("key bindings in the settings (plan key-bindings S1)", () => {
  test("missing, null or bad JSON → default bindings, never the shared default object", () => {
    for (const raw of [null, "not json", JSON.stringify({ fov: 90 })]) {
      const loaded = loadSettings(raw);
      expect(loaded.bindings, String(raw)).toEqual(DEFAULT_KEYS);
      expect(loaded.bindings).not.toBe(DEFAULT_SETTINGS.bindings);
    }
    expect(loadSettings(JSON.stringify({ fov: 90 })).fov).toBe(90);
  });

  test("stored bindings are loaded per action and round-trip", () => {
    const stored = loadSettings(JSON.stringify({ bindings: { forward: "KeyZ", jump: "Escape" } }));
    expect(stored.bindings).toEqual({ ...DEFAULT_KEYS, forward: "KeyZ" });
    expect(loadSettings(serializeSettings(stored)).bindings).toEqual(stored.bindings);
  });

  test("L7 the language: absent or unknown follows the browser (null); a known one is kept", () => {
    expect(loadSettings(null).language).toBeNull();
    expect(loadSettings(JSON.stringify({ language: "fr" })).language).toBeNull();
    const stored = loadSettings(JSON.stringify({ language: "pt-BR" }));
    expect(stored.language).toBe("pt-BR");
    expect(loadSettings(serializeSettings(stored)).language).toBe("pt-BR");
  });
});
