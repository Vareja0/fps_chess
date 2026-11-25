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

/** `action` on `code` (D4): a clash swaps the two; a refused key is refused. Never mutates `keys`. */
export function rebind(keys: Readonly<KeyBindings>, action: Action, code: string): KeyBindings | "refused" {
  if (isRefused(code)) return "refused";
  const next = { ...keys };
  const holder = ACTIONS.find((a) => keys[a] === code);
  if (holder !== undefined && holder !== action) next[holder] = keys[action];
  next[action] = code;
  return next;
}

export type ArmResult =
  | { kind: "cancelled" }
  | { kind: "refused" }
  | { kind: "bound"; keys: KeyBindings }
  | { kind: "swapped"; keys: KeyBindings; with: Action };

/** The key pressed while `action`'s button is armed (D4): Escape cancels before anything else. */
export function armKey(keys: Readonly<KeyBindings>, action: Action, code: string): ArmResult {
  if (code === "Escape") return { kind: "cancelled" };
  const next = rebind(keys, action, code);
  if (next === "refused") return { kind: "refused" };
  const holder = ACTIONS.find((a) => a !== action && keys[a] === code);
  return holder === undefined ? { kind: "bound", keys: next } : { kind: "swapped", keys: next, with: holder };
}

/** Codes whose label may come from the player's layout (D3): letters, digits, punctuation. */
const LAYOUT_CODES = /^(Key[A-Z]|Digit\d|Backquote|Minus|Equal|BracketLeft|BracketRight|Backslash|IntlBackslash|Semicolon|Quote|Comma|Period|Slash)$/;

const NAMED: Record<string, string> = {
  Space: "Space",
  ShiftLeft: "Left Shift",
  ShiftRight: "Right Shift",
  ArrowUp: "↑",
  ArrowDown: "↓",
  ArrowLeft: "←",
  ArrowRight: "→",
  Backquote: "`",
  Minus: "-",
  Equal: "=",
  BracketLeft: "[",
  BracketRight: "]",
  Backslash: "\\",
  Semicolon: ";",
  Quote: "'",
  Comma: ",",
  Period: ".",
  Slash: "/",
  Enter: "Enter",
  Backspace: "Backspace",
  CapsLock: "Caps Lock",
  Insert: "Insert",
  Delete: "Delete",
  Home: "Home",
  End: "End",
  PageUp: "Page Up",
  PageDown: "Page Down",
};

/** A key's name as shown (D3): the layout's character where it applies, else the table, else the code. */
export function keyLabel(code: string, layout?: ReadonlyMap<string, string>): string {
  const printed = LAYOUT_CODES.test(code) ? layout?.get(code) : undefined;
  if (printed !== undefined && [...printed].length === 1 && printed.trim() !== "") return printed.toUpperCase();
  const letter = /^Key([A-Z])$/.exec(code) ?? /^Digit(\d)$/.exec(code);
  if (letter) return letter[1];
  const numpad = /^Numpad(\d)$/.exec(code);
  if (numpad) return `Num ${numpad[1]}`;
  return NAMED[code] ?? code;
}

/** The duel HUD's trait chip (D3): the label uppercased, Shift kept short. */
export function traitChipLabel(code: string, layout?: ReadonlyMap<string, string>): string {
  if (code === "ShiftLeft") return "SHIFT";
  if (code === "ShiftRight") return "R SHIFT";
  return keyLabel(code, layout).toUpperCase();
}

/** The held part of an input frame from the keys down (D9). */
export function heldInput(down: ReadonlySet<string>, keys: Readonly<KeyBindings>): { move_x: number; move_z: number; ability: boolean } {
  const k = (action: Action) => (down.has(keys[action]) ? 1 : 0);
  return { move_x: k("right") - k("left"), move_z: k("forward") - k("back"), ability: down.has(keys.trait) };
}

/** The latched action a key press starts, if any (D9). */
export function pressedAction(code: string, keys: Readonly<KeyBindings>): "jump" | "trait" | "reload" | null {
  for (const action of ["jump", "trait", "reload"] as const) if (keys[action] === code) return action;
  return null;
}

const ACTION_NAMES: Record<Action, string> = {
  forward: "Move forward",
  back: "Move back",
  left: "Move left",
  right: "Move right",
  jump: "Jump",
  trait: "Trait",
  reload: "Reload",
};

/** An action's name in the Controls list (D9). */
export function actionName(action: Action): string {
  return ACTION_NAMES[action];
}
