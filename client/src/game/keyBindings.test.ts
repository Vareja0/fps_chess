import { describe, expect, test } from "vitest";
import { ACTIONS, DEFAULT_KEYS, isRefused, loadKeys, sameKeys } from "./keyBindings";

const defaults = { forward: "KeyW", back: "KeyS", left: "KeyA", right: "KeyD", jump: "Space", trait: "ShiftLeft", reload: "KeyR" };

describe("key bindings: defaults, refused, load (plan key-bindings K1-K3, K8)", () => {
  test("K1: the actions and their default keys", () => {
    expect(ACTIONS).toEqual(["forward", "back", "left", "right", "jump", "trait", "reload"]);
    expect(DEFAULT_KEYS).toEqual(defaults);
  });

  test("K2: each stored action on its own; a duplicate resets all", () => {
    for (const raw of [undefined, null, "x", [], 5]) expect(loadKeys(raw), JSON.stringify(raw)).toEqual(defaults);
    expect(loadKeys({ forward: "KeyZ" })).toEqual({ ...defaults, forward: "KeyZ" });
    for (const jump of [5, "", "Escape", "ControlLeft"]) expect(loadKeys({ jump }), String(jump)).toEqual(defaults);
    expect(loadKeys({ forward: "KeyD" })).toEqual(defaults);
    expect(loadKeys({ forward: "KeyZ", jump: "KeyZ" })).toEqual(defaults);
    expect(loadKeys({ reload: "IntlBackslash" })).toEqual({ ...defaults, reload: "IntlBackslash" });
    const loaded = loadKeys(null);
    loaded.jump = "KeyJ";
    expect(DEFAULT_KEYS.jump).toBe("Space");
  });

  test("K3: refused keys", () => {
    const refused = ["Escape", "Tab", "F1", "F5", "F12", "MetaLeft", "MetaRight", "OSLeft", "OSRight", "ContextMenu", "ControlLeft", "ControlRight", "AltLeft", "AltRight", ""];
    for (const code of refused) expect(isRefused(code), code).toBe(true);
    for (const code of ["KeyQ", "Space", "ShiftRight", "ArrowUp", "F13", "Enter", "NumLock"]) expect(isRefused(code), code).toBe(false);
  });

  test("K8: bindings compared by value", () => {
    expect(sameKeys(DEFAULT_KEYS, { ...DEFAULT_KEYS })).toBe(true);
    expect(sameKeys(DEFAULT_KEYS, { ...DEFAULT_KEYS, reload: "KeyE" })).toBe(false);
  });
});
