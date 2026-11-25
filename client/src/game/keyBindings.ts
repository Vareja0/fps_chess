// **Key binding**s (plan key-bindings D1-D9): which physical key
// (`KeyboardEvent.code`) each duel action uses. Pure: `Controls` and the
// Settings page use it, tests drive it.

/** The rebindable duel actions, in the order the Controls list shows them (D1). */
export const ACTIONS = ["forward", "back", "left", "right", "jump", "trait", "reload"] as const;
export type Action = (typeof ACTIONS)[number];
export type KeyBindings = Record<Action, string>;

export const DEFAULT_KEYS: Readonly<KeyBindings> = Object.freeze({
  forward: "KeyW",
  back: "KeyS",
  left: "KeyA",
  right: "KeyD",
  jump: "Space",
  trait: "ShiftLeft",
  reload: "KeyR",
});

/** Keys no action may take (D5): the browser's or the OS's, or Escape (releases the mouse). */
const REFUSED = new Set([
  "Escape",
  "Tab",
  "MetaLeft",
  "MetaRight",
  "OSLeft",
  "OSRight",
  "ContextMenu",
  "ControlLeft",
  "ControlRight",
  "AltLeft",
  "AltRight",
  ...Array.from({ length: 12 }, (_, i) => `F${i + 1}`),
]);

export function isRefused(code: string): boolean {
  return code === "" || REFUSED.has(code);
}

/** Stored bindings (D6): each action on its own falls back to its default; any duplicate resets all. */
export function loadKeys(raw: unknown): KeyBindings {
  const stored = typeof raw === "object" && raw !== null && !Array.isArray(raw) ? (raw as Record<string, unknown>) : {};
  const keys = { ...DEFAULT_KEYS };
  for (const action of ACTIONS) {
    const code = stored[action];
    if (typeof code === "string" && !isRefused(code)) keys[action] = code;
  }
  return new Set(Object.values(keys)).size === ACTIONS.length ? keys : { ...DEFAULT_KEYS };
}

/** Every action on the same key (D7: held keys clear only on a real change). */
export function sameKeys(a: Readonly<KeyBindings>, b: Readonly<KeyBindings>): boolean {
  return ACTIONS.every((action) => a[action] === b[action]);
}
