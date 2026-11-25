import { describe, expect, test } from "vitest";
import { ACTIONS, DEFAULT_KEYS, actionName, armKey, heldInput, isRefused, keyLabel, loadKeys, pressedAction, rebind, sameKeys, traitChipLabel } from "./keyBindings";

const defaults = { forward: "KeyW", back: "KeyS", left: "KeyA", right: "KeyD", jump: "Space", trait: "ShiftLeft", reload: "KeyR" };

describe("key bindings: defaults, refused, load (plan key-bindings K1-K3, K8)", () => {
  test("K1: the actions and their default keys", () => {
    expect(ACTIONS).toEqual(["forward", "back", "left", "right", "jump", "trait", "reload"]);
    expect(DEFAULT_KEYS).toEqual(defaults);
    expect(ACTIONS.map(actionName)).toEqual(["Move forward", "Move back", "Move left", "Move right", "Jump", "Trait", "Reload"]);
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

describe("rebind, arm and labels (K4, K4b, K5)", () => {
  test("K4: rebinding swaps on a clash, refuses refused keys, never mutates", () => {
    const keys = { ...DEFAULT_KEYS };
    expect(rebind(keys, "jump", "KeyF")).toEqual({ ...defaults, jump: "KeyF" });
    expect(rebind(keys, "jump", "KeyW")).toEqual({ ...defaults, jump: "KeyW", forward: "Space" });
    expect(rebind(keys, "jump", "Space")).toEqual(defaults);
    expect(rebind(keys, "jump", "Tab")).toBe("refused");
    expect(rebind(keys, "jump", "")).toBe("refused");
    expect(keys).toEqual(defaults);
  });

  test("K4b: an armed key press: Escape cancels first, refused stays armed, else bound or swapped", () => {
    const keys = { ...DEFAULT_KEYS };
    expect(armKey(keys, "jump", "Escape")).toEqual({ kind: "cancelled" });
    for (const code of ["Tab", "ControlLeft", "F5", ""]) expect(armKey(keys, "jump", code), code).toEqual({ kind: "refused" });
    expect(armKey(keys, "jump", "KeyF")).toEqual({ kind: "bound", keys: { ...defaults, jump: "KeyF" } });
    expect(armKey(keys, "jump", "KeyW")).toEqual({ kind: "swapped", keys: { ...defaults, jump: "KeyW", forward: "Space" }, with: "forward" });
    expect(armKey(keys, "jump", "Space")).toEqual({ kind: "bound", keys: defaults });
  });

  test("K5: labels from the table, or the layout for letters, digits and punctuation", () => {
    const table: [string, string][] = [
      ["KeyW", "W"], ["Digit3", "3"], ["Numpad3", "Num 3"], ["ShiftLeft", "Left Shift"], ["ShiftRight", "Right Shift"],
      ["Space", "Space"], ["ArrowUp", "↑"], ["ArrowLeft", "←"], ["Semicolon", ";"], ["PageUp", "Page Up"],
      ["CapsLock", "Caps Lock"], ["IntlBackslash", "IntlBackslash"],
    ];
    for (const [code, label] of table) expect(keyLabel(code), code).toBe(label);
    const azerty = new Map([["KeyW", "z"], ["Semicolon", "m"], ["KeyQ", "Dead"], ["KeyE", "ab"], ["Space", " "], ["Numpad3", "3"], ["ShiftLeft", "x"], ["KeyS", "ß"]]);
    const labelled: [string, string][] = [
      ["KeyW", "Z"], ["Semicolon", "M"], ["KeyQ", "Q"], ["KeyE", "E"], ["Space", "Space"], ["Numpad3", "Num 3"], ["ShiftLeft", "Left Shift"], ["KeyS", "SS"],
    ];
    for (const [code, label] of labelled) expect(keyLabel(code, azerty), code).toBe(label);
  });

  test("K5: the duel HUD's trait chip stays narrow", () => {
    expect(["ShiftLeft", "ShiftRight", "KeyE", "CapsLock"].map((c) => traitChipLabel(c))).toEqual(["SHIFT", "R SHIFT", "E", "CAPS LOCK"]);
  });
});

describe("held keys and presses (K6, K7)", () => {
  const held = (codes: string[], keys = DEFAULT_KEYS) => heldInput(new Set(codes), keys);

  test("K6: movement and the held trait from the bound keys", () => {
    expect(held(["KeyW", "KeyD"])).toEqual({ move_x: 1, move_z: 1, ability: false });
    expect(held(["KeyW", "KeyS"]).move_z).toBe(0);
    expect(held(["KeyA"]).move_x).toBe(-1);
    expect(held(["KeyA", "KeyD"]).move_x).toBe(0);
    expect(held(["ShiftLeft"]).ability).toBe(true);
    expect(held(["ShiftRight"]).ability).toBe(false);
    const zqsd = { ...DEFAULT_KEYS, forward: "KeyZ" };
    expect(held(["KeyW"], zqsd).move_z).toBe(0);
    expect(held(["KeyZ"], zqsd).move_z).toBe(1);
  });

  test("K7: presses of the latched actions", () => {
    expect(["Space", "ShiftLeft", "KeyR", "KeyW"].map((c) => pressedAction(c, DEFAULT_KEYS))).toEqual(["jump", "trait", "reload", null]);
    const keys = { ...DEFAULT_KEYS, reload: "KeyE" };
    expect([pressedAction("KeyE", keys), pressedAction("KeyR", keys)]).toEqual(["reload", null]);
  });
});
