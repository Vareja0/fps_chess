# Plan: client duel view and HUD

Issues: #10 (and #17, folded in: Q1). Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Duel HUD**, **Outcome panel**,
**First-person view**, **Board view**, **Duel**, **Duelist**, **Attacker**, **Defender**, **Health**, **Weapon**,
**Magazine**, **Reload**, **Hit**, **Result**, **Time limit**, **Grace period**), [ADR-0002](../adr/0002-threejs-client-with-hand-mirrored-protocol.md),
plans [capture-duel](capture-duel.md), [weapons](weapons.md), [cartoon-look](cartoon-look.md), [smooth-own-movement](smooth-own-movement.md).

## Goal

Give the duel a proper first-person presentation: a dedicated duel HUD, a first-person weapon model, a damage
indicator, the opponent drawn as its chess piece, an outcome panel after the duel, and clear pointer-lock prompts.
Client only: no server or protocol change.

## Already done (kept)

First-person switch on duel start / board view on duel end, crosshair, hit marker, muzzle flash, tracers,
`Esc` brings the click overlay back, pointer lock released at duel end.

## Out of scope

Directional damage indicator, gun models / animations beyond the kick, sounds, per-piece hitboxes, a duel-end
camera in the arena.

## Decisions

| # | Decision |
| --- | --- |
| D1 | Opponent body (Q1, #17): the chess-set template of the opponent's piece kind (from the duel phase: `attacker` / `defender` and my side) in its side's toon colour, outlined, scaled uniformly so its height equals the hitbox height **1.8** (`HITBOX_HEIGHT`, mirrored client constant next to `EYE_HEIGHT` in `game/aim.ts`), feet at y = 0, rotated by the entity's yaw like the capsule today. Before the chess set has loaded: the placeholder piece shape (`placeholderPiece`) scaled the same way. `GameScene.setDuelOpponent(piece: Piece)` is called on every duel-start `MatchState` (incl. rejoin); it replaces `startBoardView`'s side-only colour logic for bodies and rebuilds cached body meshes. The capsule `playerMesh` is removed. |
| D2 | Duel HUD (Q2), DOM elements shown only in a duel; the status line is hidden in a duel. Top centre: banner `White bishop vs Black pawn`, below it the time left `0:42` or, while paused, `Waiting for opponent 0:12`. Under the banner: enemy health bar + number. Bottom left: own health bar + number. Bottom right: `Pistol 7/8` / `Pistol Reloading…` (existing `weaponHud`). The values come from one pure function `duelHud(...)` (D9). |
| D3 | Weapon model (Q3): a box in the camera's space at (0.25, −0.22, −0.5) from the eye, pointing forward, in a flat toon colour per weapon with an outline; only in a duel. Sizes (width × height × length, metres): pistol 0.06 × 0.10 × 0.20, shotgun 0.09 × 0.10 × 0.55, SMG 0.07 × 0.11 × 0.32, assault rifle 0.07 × 0.10 × 0.50, LMG 0.10 × 0.14 × 0.65. Colours: pistol `#6B6F78`, shotgun `#8A5A3C`, SMG `#4C5A6B`, assault rifle `#3F4A3A`, LMG `#2E2E33`. On each own trigger pull it moves 0.05 m back toward the camera and returns over 60 ms. The camera is added to the scene so its children render. |
| D4 | Damage indicator (Q4): when a snapshot shows my health lower than the previous snapshot's, a red vignette at the screen edges flashes for 300 ms with opacity `min(1, drop / 40)` (a pistol hit at range, 8 → 0.2; an LMG hit, 18 → 0.45; a full shotgun blast, 64 → 1). Not shown for the first snapshot of a duel. |
| D5 | Outcome panel (Q5): on `duel_ended` the client shows the outcome panel over the board view for **3 s**; it closes by itself or on a click; a new `duel_ended` replaces it; `match_ended` hides it (the game-over panel takes over). Text from pure `outcomeText(...)` (D9): headline `Duel won — eliminated` / `Duel lost — time up` / `… — opponent didn't return` (existing `duelEndedText`), and a board line from my side, square = the capture's target square, taken from the post-duel `MatchState`'s `last_move.to` (D6): attacker won `Your bishop took the pawn on d5.`; attacker lost `Your bishop was lost; their pawn holds d5.`; defender won `Your pawn held d5; their bishop was lost.`; defender lost `Your pawn on d5 was taken by their bishop.` The duel toast is removed. |
| D6 | Order on the wire is `duel_ended` then the post-duel `MatchState` (its `last_move` is the capture; for a failed capture too, CD-D8). So the panel is shown when that `MatchState` arrives: `duel_ended` is stored, and the next chess-phase `MatchState` shows the panel with `last_move.to` as the square (en passant: the panel names the target square, not the taken pawn's square). If `match_ended` comes instead, nothing is shown (game over takes over). |
| D7 | Pointer lock (Q6): at duel start the overlay text is `Click to fight — your bishop vs their pawn` (pure `fightPrompt`); `Esc` shows it again; duel end releases the lock (as now). Inputs are sampled and sent only while the pointer is locked (`controls.locked`); unlocked ticks call `predictor.hold()` like paused ones. |
| D8 | The board-view status line, buttons and clocks are unchanged outside duels. |
| D9 | Pure, unit-tested functions (`client/src/ui/text.ts`, `client/src/render/meshes.ts`, `client/src/game/`): `duelHud`, `outcomeText`, `fightPrompt`, `damageFlash`, `weaponModelSize`, `scaleToHeight`. DOM and Three.js wiring is checked manually. |

## Expected behaviours (Vitest)

Text (`client/src/ui/text.ts`):

- H1. `duelHud({ attacker: white bishop, defender: black pawn, mySide: "white", myHealth: 80, enemyHealth: 60, timeLeftMs: 42_000, waitingGraceMs: null, weapon: pistol view, ammo: 7, reloading: false })` → `{ banner: "White bishop vs Black pawn", timer: "0:42", myHealth: 80, enemyHealth: 60, weapon: "Pistol 7/8" }`; with `waitingGraceMs: 12_000` → `timer: "Waiting for opponent 0:12"`; healths clamped to [0, 100].
- O1. `outcomeText(...)` for the four rows of D5 with bishop (attacker, white) vs pawn (defender, black) on d5, from each side, plus the headline for each reason (eliminated / time up / opponent didn't return).
- P1. `fightPrompt(myPiece, enemyPiece)` → `Click to fight — your bishop vs their pawn`.

Game (`client/src/game/damage.ts`):

- D1. `damageFlash(prev, now)`: (100, 92) → 0.2; (100, 82) → 0.45; (100, 36) → 1; (80, 80) → 0; (null, 100) → 0 (first snapshot); health going up → 0.

Meshes (`client/src/render/meshes.ts`):

- M1. `scaleToHeight(obj, 1.8)`: a 3.3-tall box ends 1.8 tall (world bounding box), feet (min y) at 0; a 1.5-tall one too.
- M2. `duelBody(template | null, kind, color)`: with a template → scaled to 1.8, toon material of the side's colour; without → placeholder of that kind scaled to 1.8.
- M3. `weaponModelSize(kind)`: the D3 sizes; LMG longest, pistol shortest; every model's material has an outline (no opt-out).

Manual (C):

- C1. Duel start: overlay `Click to fight — …`; after the click the duel HUD shows banner, timer, both health bars, weapon/ammo; status line hidden; weapon box bottom right kicks on each shot.
- C2. Getting hit flashes red edges; hitting shows the hit marker (existing).
- C3. The opponent is its piece model in its colour, 1.8 m tall, turning with its aim; before the set loads, a placeholder shape.
- C4. Duel end: back to the board, outcome panel for 3 s with the right lines; a king's lost duel shows game over instead.
- C5. `Esc` mid-duel: overlay back; no movement or shots while unlocked.

## Edge cases

- Rejoin mid-duel: duel-start handling runs again (body, HUD, prompt); damage flash skips the first snapshot.
- Paused duel: HUD timer shows the grace countdown; no inputs (unchanged).
- `duel_ended` followed by `match_ended` (king lost, or opponent forfeit after grace): no outcome panel, game over.
- Outcome panel open when the next duel starts: closed.

## Affected files

- `client/src/ui/text.ts` (+ tests), `client/src/game/damage.ts` (new) + test, `client/src/game/aim.ts` (`HITBOX_HEIGHT`),
  `client/src/render/meshes.ts` (+ tests: `scaleToHeight`, `duelBody`, `weaponModelSize`), `client/src/render/scene.ts`
  (opponent body, weapon model, camera in scene), `client/src/ui/hud.ts` and `client/index.html` (duel HUD, vignette,
  outcome panel), `client/src/main.ts` (wiring, inputs only when locked).
- Docs: `docs/architecture/README.md` rendering/UI rows.

## Implementation order

1. **Pure text**: `duelHud`, `outcomeText`, `fightPrompt`: H1, O1, P1.
2. **Duel HUD + prompt + lock-gated inputs**: DOM, `main.ts` (C1 HUD part, C5).
3. **Outcome panel**: D5/D6 wiring, toast removed (C4).
4. **Damage flash**: `damageFlash` + vignette: D1 (C2).
5. **Opponent body**: `scaleToHeight`, `duelBody`, `setDuelOpponent`: M1, M2 (C3).
6. **Weapon model**: `weaponModelSize`, camera-space box, kick: M3 (C1 model part).
7. **Docs**; close #17 with #10.
