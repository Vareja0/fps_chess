# Plan: key rebinding in Settings

Issue: #66. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Key binding**, **Trait**, **Duel**, **Debug stats**),
[plan interface](interface.md) (D5: settings stored locally, validated per field, applied live). No ADR: a local
setting, cheap to change.

## Goal

A player can move any duel action to any key, and the keys are labelled as their keyboard layout prints them. (Bindings are physical keys, so the default positions already work on AZERTY; the gain there is the labels. Known limitation: without `navigator.keyboard.getLayoutMap()` (Firefox, Safari) labels follow the US layout, e.g. `W` for the key that types Z on AZERTY.)

## Out of scope

- Mouse buttons (fire stays the left button; nothing binds to mouse buttons).
- Escape (release the mouse), F3 (debug stats), Enter in the menu: fixed.
- Several keys per action, gamepads, key combinations, a server-side copy of the bindings.

## Decisions

| # | Decision |
|---|---|
| D1 (Q1) | **Actions:** `forward` (KeyW), `back` (KeyS), `left` (KeyA), `right` (KeyD), `jump` (Space), `trait` (ShiftLeft), `reload` (KeyR), in that order in the Controls list and in storage. The help texts name the move keys in the order forward, left, back, right (`WASD`), the one exception. Keyboard only. |
| D2 (Q2) | **One key per action.** Right Shift no longer triggers the trait unless bound. |
| D3 (Q3) | **Physical keys:** a binding is a `KeyboardEvent.code`. **Labels:** `keyLabel(code, layout)`: only for `Key*`, `Digit*` and the punctuation codes (`Backquote`, `Minus`, `Equal`, `BracketLeft`, `BracketRight`, `Backslash`, `IntlBackslash`, `Semicolon`, `Quote`, `Comma`, `Period`, `Slash`), if `layout` (the `navigator.keyboard.getLayoutMap()` result, `Map<code, key>`) has the code and its value is one non-whitespace character, that character uppercased (AZERTY's `KeyW` → `Z`; "one character" counts code points of the raw value, before uppercasing, so `ß` → `SS` is fine); every other code (`Space`, `Numpad*`, Shift, arrows, …) and every other case uses a fixed table: `KeyX` → `X`, `DigitN` → `N`, `NumpadN` → `Num N`, `Space` → `Space`, `ShiftLeft`/`ShiftRight` → `Left Shift`/`Right Shift`, `ArrowUp/Down/Left/Right` → `↑ ↓ ← →`, `Backquote` → `` ` ``, `Minus` → `-`, `Equal` → `=`, `BracketLeft` → `[`, `BracketRight` → `]`, `Backslash` → `\`, `Semicolon` → `;`, `Quote` → `'`, `Comma` → `,`, `Period` → `.`, `Slash` → `/`, `Enter` → `Enter`, `Backspace` → `Backspace`, `CapsLock` → `Caps Lock`, `Insert/Delete/Home/End/PageUp/PageDown` → those words (`Page Up`, `Page Down`); anything else → the code itself. The layout map is read once at startup (`main.ts`, `navigator.keyboard?.getLayoutMap?.()`, errors ignored); when it arrives the Controls buttons, the HUD trait chip, the overlay and the How to play line all redraw. A layout change later (`layoutchange`) is out of scope. Labels show in: the Controls list, the duel HUD's trait key chip (today the fixed `SHIFT`: the chip shows `traitChipLabel(code, layout)` = the label uppercased, except `ShiftLeft` → `SHIFT` and `ShiftRight` → `R SHIFT`, to keep it narrow), the How to play line, and the click-to-play overlay (its base text; each duel replaces it with its own fight prompt, so in practice the key names show there only before a first duel — noted in code review, accepted). |
| D4 (Q4) | **Rebinding:** Settings gains a **Controls** section: 7 rows (action name, key button). Clicking a button arms it (`Press a key…`; the other six key buttons disabled; Reset controls, Restore defaults and the Header stay enabled, and using them cancels; clicking the armed button again cancels); the next `keydown` (any `e.repeat` ignored) binds that `code`; Escape cancels (button back to its label); a click elsewhere, the window losing focus (`blur`), leaving the Settings page, Reset controls and Restore defaults also cancel. If the code is already another action's, the two **swap** and a note under the list says `Swapped with Move forward` (the other action's name) until the next arm. The armed key press is decided by the pure `armKey(keys, action, code)` (D9): **Escape (`e.code === "Escape"`) is checked first and cancels with no message**; then a refused code (D5) → `That key can't be used`, still armed; else bound or swapped. Capture: while armed only, a capture-phase `keydown` listener on `window` calls `preventDefault` and `stopImmediatePropagation` (so `Controls` and the board-view Escape handler never see it), and swallows the `keyup` of the same `code` the same way (so a Space or Enter on the focused button cannot click it again); the listener is removed when the arm ends. It also hides that one press from `main.ts`'s audio-unlock listener: harmless, the click that armed the button already unlocked audio. A **Reset controls** button restores the 7 defaults. The Settings page's existing **Restore defaults** restores them too (they are settings). |
| D5 (Q5) | **Refused codes:** `Escape`, `Tab`, `F1`–`F12`, `MetaLeft`, `MetaRight`, `OSLeft`, `OSRight`, `ContextMenu`, `ControlLeft`, `ControlRight`, `AltLeft`, `AltRight`. Pressing one while armed (Escape aside, which cancels: D4) shows `That key can't be used` under the list and stays armed. Also refused: an empty code (`""`, some virtual keyboards). Intentionally allowed: `F13`–`F24`, `PrintScreen`, `Pause`, `NumLock`, `ScrollLock`, `Enter`, `Backspace` and the rest. |
| D6 (Q6) | **Storage:** `Settings.bindings: KeyBindings` (`Record<Action, string>`) inside `fps-chess-settings` (field `bindings`; named so it never reads as a storage key). Load: each action on its own — a missing, non-string, empty or refused code → that action's default; then, if any two actions share a code → all 7 defaults. Codes not in the label table are allowed (labelled by the code). |
| D7 (Q7) | **Applied** on the next frame (`controls.configure(settings)`); the set of held keys is cleared when `configure` gets bindings that differ by value from the current ones (`sameKeys(a, b)`, pure, D9; a slider change clears nothing). `Controls` calls no `preventDefault` on bound keys in a duel, as today. Settings is only reachable from the menu. |
| D8 (Q8) | **Glossary:** **Key binding** (done). |
| D9 | **Shape.** Pure `client/src/game/keyBindings.ts`: `ACTIONS`, `type Action`, `type KeyBindings`, `DEFAULT_KEYS`, `isRefused(code)`, `loadKeys(raw: unknown): KeyBindings`, `rebind(keys, action, code): KeyBindings \| "refused"` (swap on conflict; binding an action to its own key → unchanged), `sameKeys(a, b)` (every action equal), `armKey(keys, action, code)` → `{kind: "cancelled"}` (Escape) \| `{kind: "refused"}` \| `{kind: "bound", keys}` \| `{kind: "swapped", keys, with: Action}`, `keyLabel(code, layout?)`, `actionName(action)` (`Move forward`, `Move back`, `Move left`, `Move right`, `Jump`, `Trait`, `Reload`). `Controls` uses the bindings: `move_x` = right − left, `move_z` = forward − back, the jump / trait / reload latches on their bound codes (`!e.repeat`, while locked, as today), the held trait key → `ability`. The pure part of the sampling, `heldInput(down: Set<string>, keys)` → `{move_x, move_z, ability}` and `pressedAction(code, keys): "jump" \| "trait" \| "reload" \| null`, lives in `keyBindings.ts` and is tested; `Controls` (DOM events) is not. Help texts are pure in `ui/text.ts`: `overlayText(labels)` → `Click to play (WASD + mouse)` for the defaults (the four move labels joined without spaces when all are one character, else joined with `/`), `howToPlayControls(labels)` → `In a duel: WASD moves, mouse aims, click fires, R reloads, Space jumps, Left Shift uses your piece's trait.` with the bound labels. |

## Expected behaviours (tests)

Bindings (`client/src/game/keyBindings.test.ts`):

- K1: `DEFAULT_KEYS` = forward KeyW, back KeyS, left KeyA, right KeyD, jump Space, trait ShiftLeft, reload KeyR; `ACTIONS` in that order.
- K2: `loadKeys`: `undefined`, `null`, `"x"`, `[]` → defaults; `{forward: "KeyZ"}` → defaults but forward KeyZ; `{jump: 5}`, `{jump: ""}`, `{jump: "Escape"}`, `{jump: "ControlLeft"}` → jump Space; `{forward: "KeyD"}` (duplicates right) → all defaults; `{forward: "KeyZ", jump: "KeyZ"}` → all defaults; an unknown code `{reload: "IntlBackslash"}` → kept; the result never shares an object with `DEFAULT_KEYS` (mutating it leaves `DEFAULT_KEYS` unchanged).
- K3: `isRefused` true for each D5 code, `F1`, `F12` and `""`; false for `KeyQ`, `Space`, `ShiftRight`, `ArrowUp`, `F13`.
- K4: `rebind(defaults, "jump", "KeyF")` → jump KeyF, rest unchanged; `rebind(defaults, "jump", "KeyW")` → jump KeyW, forward Space (swap); `rebind(defaults, "jump", "Space")` → unchanged; `rebind(defaults, "jump", "Tab")` and `rebind(defaults, "jump", "")` → `"refused"`; the input object is not mutated.
- K4b: `armKey(defaults, "jump", …)`: `Escape` → cancelled; `Tab`, `ControlLeft`, `F5`, `""` → refused; `KeyF` → bound (jump KeyF); `KeyW` → swapped with `forward` (forward Space); `Space` → bound, unchanged.
- K8: `sameKeys(defaults, {...defaults})` → true; with one action changed → false.
- K5: `keyLabel`: no layout: KeyW → W, Digit3 → 3, Numpad3 → Num 3, ShiftLeft → Left Shift, ShiftRight → Right Shift, Space → Space, ArrowUp → ↑, Semicolon → ;, PageUp → Page Up, IntlBackslash → IntlBackslash; layout `{KeyW: "z", Semicolon: "m"}` → KeyW → Z, Semicolon → M; layout value `"Dead"` or multi-character → the table; layout `{Space: " ", Numpad3: "3", ShiftLeft: "x"}` → Space, Num 3, Left Shift (layout ignored for those codes). `traitChipLabel`: ShiftLeft → SHIFT, ShiftRight → R SHIFT, KeyE → E, CapsLock → CAPS LOCK.
- K6: `heldInput`: defaults with {KeyW, KeyD} → move_z 1, move_x 1, ability false; {KeyW, KeyS} → move_z 0; {KeyA} → move_x −1, {KeyA, KeyD} → move_x 0; {ShiftLeft} → ability true; {ShiftRight} → false; rebound forward KeyZ with {KeyW} → move_z 0, with {KeyZ} → 1.
- K7: `pressedAction`: defaults Space → jump, ShiftLeft → trait, KeyR → reload, KeyW → null; rebound reload KeyE → KeyE reload, KeyR null.

Settings (`client/src/game/settings.test.ts`):

- S1: stored settings without `bindings`, `null` raw and invalid JSON → default keys (never the `DEFAULT_SETTINGS.bindings` object itself: every return path copies them; `RANGES`'s `Exclude` gains `"bindings"`), the other fields as before; with `bindings` → `loadKeys` applied (an invalid one falls back); `serializeSettings` round-trips the bindings; `DEFAULT_SETTINGS.bindings` is never shared with a loaded result.

Text (`client/src/ui/text.test.ts`):

- T1 (labels passed as `{forward, left, back, right, jump, trait, reload}`): defaults → `Click to play (WASD + mouse)` and `In a duel: WASD moves, mouse aims, click fires, R reloads, Space jumps, Left Shift uses your piece's trait.`; AZERTY labels (Z, Q, S, D) → `Click to play (ZQSD + mouse)`; arrows → `↑←↓→`; a move label longer than one character (e.g. `Num 8`) → `Num 8/Num 4/Num 5/Num 6`.

Manual: rebind in Settings (arm, bind, swap shown, Escape cancels, refused key message, Space/Enter on the armed button binds once and does not re-arm, blur cancels, Escape cancels with no message, Reset controls, Restore defaults), a quick tap of the trait key still triggers it (the latch), play a duel with rebound keys (move, jump, trait, reload; the HUD trait chip shows the key), labels on an AZERTY layout in Chrome, settings survive a reload.

## Affected files and interfaces

- `client/src/game/keyBindings.ts` (+ test) — new (D9).
- `client/src/game/settings.ts` (+ test): `Settings.bindings`, load, defaults.
- `client/src/input/controls.ts`: uses the bindings (`configure` takes `{sensitivity, invertY, bindings}`, an extension of interface D5), clears held keys on change.
- `client/src/ui/text.ts` (+ test): `overlayText`, `howToPlayControls`.
- `client/src/ui/menu.ts`: the Controls section, armed state, capture, `readSettings` keeps `bindings`, `fillSettings` shows them.
- `client/src/ui/hud.ts`: `setTraitKey(label)`, overlay text.
- `client/src/main.ts`: layout map, labels to menu and HUD.
- `client/index.html`: Controls section markup and CSS (theme variables), How to play line and overlay become filled by code.
- `docs/game-design.md`: every mention of Shift as the trait key ("the trait key is **Shift**" → "the trait key (Left Shift by default, rebindable)"; the Rook's "while Shift and forward are held" → "while the trait key and forward are held").
- `GLOSSARY.md`: **Key binding** (written during planning, committed with the plan).
- `CLAUDE.md` + `AGENTS.md` (identical): Vitest list names `keyBindings.ts`; current-code line mentions rebinding.

## Slices

1. Bindings: defaults, refused, load, `sameKeys` (K1–K3, K8).
2. Bindings: rebind, arm and labels (K4, K4b, K5).
3. Bindings: held input and presses (K6, K7), pure only.
4a. Settings field (S1).
4b. `Controls` switched to the bindings (`configure` with `bindings`, clears on a change by value).
5. Help texts (T1).
6a. Settings Controls section (`menu.ts`, markup, CSS with theme variables; `uiTheme.test.ts` green; labels without a layout until 6b); build.
6b. Labels in the HUD chip, overlay and How to play; the layout map in `main.ts` and the redraw; build; manual.
7. Docs.
