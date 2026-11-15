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
| D2 | Duel HUD (Q2), DOM elements shown only in a duel; the status line is hidden in a duel. Top centre: banner `White bishop vs Black pawn`, below it the time left `0:42` or, while paused, `Waiting for opponent 0:12`. Under the banner: enemy health bar + number. Bottom left: own health bar + number. Bottom right: `Pistol 7/8` / `Pistol Reloading…` (existing `weaponHud`). The values come from one pure function `duelHud({ attacker: Piece, defender: Piece, myHealth, enemyHealth, timeLeftMs, waitingGraceMs: number \| null, weapon: { kind, ammo, magazine, reloading } })` → `{ banner, timer, myHealth, enemyHealth, weapon }` (D9); it replaces `duelStatus`, which is removed with its tests and the duel branch of `statusLine` in `main.ts`. `duelEndedText` and `weaponHud` keep their signatures and tests. |
| D3 | Weapon model (Q3): a box in the camera's space at (0.25, −0.22, −0.5) from the eye, pointing forward, in a flat toon colour per weapon with an outline; only in a duel. Sizes (width × height × length, metres): pistol 0.06 × 0.10 × 0.20, shotgun 0.09 × 0.10 × 0.55, SMG 0.07 × 0.11 × 0.32, assault rifle 0.07 × 0.10 × 0.50, LMG 0.10 × 0.14 × 0.65. Colours: pistol `#6B6F78`, shotgun `#8A5A3C`, SMG `#4C5A6B`, assault rifle `#3F4A3A`, LMG `#2E2E33`. On each own trigger pull it moves back toward the camera by `kickOffset(msSinceShot)` = 0.05 × (1 − ms / 60) for 0 ≤ ms < 60, else 0. The model is built by `weaponMesh(kind)` (toon material of the colour, no outline opt-out). The camera is added to the scene so its children render; the weapon model is hidden on `leaveFirstPerson` and shown on `enterFirstPerson`. |
| D4 | Damage indicator (Q4): when a snapshot shows my health lower than the previous snapshot's, a red vignette at the screen edges flashes with peak opacity `min(1, drop / 40)`, fading linearly to 0 over 300 ms (CSS transition) (a pistol hit at range, 8 → 0.2; an LMG hit, 18 → 0.45; a full shotgun blast, 64 → 1). Not shown for the first snapshot of a duel. |
| D5 | Outcome panel (Q5): a small panel in the upper half of the board view (not a full-screen modal), shown for **3 s** from the moment it appears; a click on it closes it and is not passed on to the board; the rest of the screen stays usable (board selection works while it is open); a new panel replaces an open one; `match_ended`, a new duel start, Play again and a failed rejoin close it. Text from pure `outcomeText({ winner: DuelRole, reason: DuelEndReason, attacker: PieceKind, defender: PieceKind, myRole: DuelRole, square: Square \| null })` → `{ headline, board }`: headline from `duelEndedText`; board line (square written like `d5` by a new `squareName` in `game/board.ts`): attacker won `Your bishop took the pawn on d5.`; attacker lost `Your bishop was lost; their pawn holds d5.`; defender won `Your pawn held d5; their bishop was lost.`; defender lost `Your pawn on d5 was taken by their bishop.`; `board` is null when `square` is null (headline only). The duel toast is removed. |
| D6 | Message order is `duel_ended`, then a chess-phase `MatchState` (its `last_move` is the capture), then — only if the game ended on the board — `match_ended`; in that case that `MatchState` is the final one, with `clocks.running` null (MP-D27). A pure `OutcomeQueue` (`client/src/game/outcome.ts`) drives the panel: `duelEnded(info)` stores `{ winner, reason, attacker kind, defender kind, myRole }` (pieces and role taken from the duel phase still shown when `duel_ended` arrives); `state(phase, running, lastMove)` returns the text to show **only** for a chess-phase state with `running` not null, and clears the stored value on any chess-phase state (consumed once, shown or not); `clear()` on duel start, Play again, failed rejoin and `match_ended`. So a king's lost duel shows no panel (no flicker), a later draw-offer state shows nothing stale, and a dropped `duel_ended` shows nothing. `square` is `lastMove.to`; for en passant that is the empty target square, not the taken pawn's (accepted). Every capture that ends the game on the board (king lost its duel, or a checkmating capture) shows no panel: game over replaces it. |
| D7 | Pointer lock (Q6): at duel start the overlay text is `Click to fight — your bishop vs their pawn` (pure `fightPrompt`); `Esc` shows it again; duel end releases the lock (as now). Inputs are sampled and sent only while the pointer is locked (`controls.locked`); unlocked ticks call `predictor.hold()` like paused ones, drop a pending reload (`dropReload`) and losing the lock clears the held fire flag, so nothing fires on re-lock. |
| D8 | The board-view status line, buttons and clocks are unchanged outside duels. |
| D9 | Pure, unit-tested functions (`client/src/ui/text.ts`, `client/src/render/meshes.ts`, `client/src/game/`): `duelHud`, `outcomeText`, `squareName`, `OutcomeQueue`, `fightPrompt`, `damageFlash`, `kickOffset`, `weaponModelSize`, `weaponMesh`, `scaleToHeight`, `duelBody`. DOM and Three.js wiring is checked manually. |

## Expected behaviours (Vitest)

Text (`client/src/ui/text.ts`):

- H1. `duelHud({ attacker: white bishop, defender: black pawn, myHealth: 80, enemyHealth: 60, timeLeftMs: 42_000, waitingGraceMs: null, weapon: { kind: "pistol", ammo: 7, magazine: 8, reloading: false } })` → `{ banner: "White bishop vs Black pawn", timer: "0:42", myHealth: 80, enemyHealth: 60, weapon: "Pistol 7/8" }`; with `waitingGraceMs: 12_000` → `timer: "Waiting for opponent 0:12"`; reloading → `weapon: "Pistol Reloading…"`; healths clamped to [0, 100].
- O1. `outcomeText` for the four rows of D5 with bishop (attacker) vs pawn (defender) on d5 (file 3, rank 4), from each side, plus the headline for each reason (eliminated / time up / opponent didn't return); `square: null` → `board: null`.
- O2. `squareName({ file: 3, rank: 4 })` → `d5`; a1 and h8.
- O3. `OutcomeQueue`: `duelEnded` then a chess state with `running: "black"` and `lastMove.to` d5 → text (once); a second chess state → null. `duelEnded` then a final state (`running: null`) → null. A chess state with nothing stored → null. `clear()` after `duelEnded` → the next state gives null. A duel-phase state neither shows nor clears.
- P1. `fightPrompt(myPiece, enemyPiece)` → `Click to fight — your bishop vs their pawn`.

Game (`client/src/game/damage.ts`):

- DF1. `damageFlash(prev, now)`: (100, 92) → 0.2; (100, 82) → 0.45; (100, 36) → 1; (80, 80) → 0; (null, 100) → 0 (first snapshot); health going up → 0.

Meshes (`client/src/render/meshes.ts`):

- M1. `scaleToHeight(obj, 1.8)`: a 3.3-tall box ends 1.8 tall (world bounding box), feet (min y) at 0; a 1.5-tall one too.
- M2. (Tests build synthetic `THREE.Group`s and call `updateMatrixWorld` before measuring.) `duelBody(template | null, kind, color)`: with a template → scaled to 1.8, toon material of the side's colour; without → placeholder of that kind scaled to 1.8.
- M3. `weaponModelSize(kind)`: the D3 sizes; LMG longest, pistol shortest.
- M4. `weaponMesh(kind)`: a box of that size, toon material of the D3 colour, `material.userData.outlineParameters` undefined (outlined).
- K1. `kickOffset`: 0 ms → 0.05; 30 ms → 0.025; 60 ms and later → 0; negative → 0.

Manual (C):

- C1. Duel start: overlay `Click to fight — …`; after the click the duel HUD shows banner, timer, both health bars, weapon/ammo; status line hidden; weapon box bottom right kicks on each shot.
- C2. Getting hit flashes red edges; hitting shows the hit marker (existing).
- C3. The opponent is its piece model in its colour, 1.8 m tall, turning with its aim; before the set loads, a placeholder shape. Shots that look like body hits register (models are scaled by height only; the hitbox is a 0.4 m-radius cylinder).
- C4. Duel end: back to the board, outcome panel for 3 s with the right lines, clickable away, board still usable; a king's lost duel shows game over with no panel flash.
- C5. `Esc` mid-duel: overlay back; no movement or shots while unlocked.

## Edge cases

- Rejoin mid-duel: duel-start handling runs again (body, HUD, prompt); damage flash skips the first snapshot.
- Paused duel: HUD timer shows the grace countdown; no inputs (unchanged).
- `duel_ended`, final `MatchState`, `match_ended` (king lost): no panel (final state has no running clock).
- Opponent forfeits after grace: `duel_ended`, a normal post-duel state (panel shows), then `match_ended` closes it and game over takes over.
- Outcome panel open when the next duel starts: closed.
- A player who rejoins after their grace ran out never got `duel_ended`: no panel (the match is over anyway).

## Affected files

- `client/src/ui/text.ts` (+ tests), `client/src/game/damage.ts` (new) + test, `client/src/game/aim.ts` (`HITBOX_HEIGHT`, header comment updated: mirrors `duel.rs`), `client/src/game/outcome.ts` (new) + test, `client/src/game/board.ts` (`squareName`),
  `client/src/render/meshes.ts` (+ tests: `scaleToHeight`, `duelBody`, `weaponModelSize`), `client/src/render/scene.ts`
  (opponent body, weapon model, camera in scene), `client/src/ui/hud.ts` and `client/index.html` (duel HUD, vignette,
  outcome panel), `client/src/main.ts` (wiring, inputs only when locked), `client/src/input/controls.ts` (fire flag cleared on unlock).
- Docs: `docs/architecture/README.md` rendering/UI rows.

## Implementation order

Each slice: tests first, `npm test`, `npm run build`, commit.

1. **Duel HUD**: `duelHud` (H1), DOM, status line hidden in duels, `duelStatus` removed (C1 HUD part).
2. **Pointer lock**: `fightPrompt` (P1), overlay text, lock-gated inputs, fire/reload cleared when unlocked (C5).
3. **Outcome panel**: `squareName`, `outcomeText`, `OutcomeQueue` (O1–O3), panel DOM, toast removed (C4).
4. **Damage flash**: `damageFlash` (DF1) + vignette (C2).
5. **Opponent body**: `HITBOX_HEIGHT`, `scaleToHeight`, `duelBody`, `setDuelOpponent` (M1, M2) (C3).
6. **Weapon model**: `weaponModelSize`, `weaponMesh`, `kickOffset` (M3, M4, K1), camera-space box (C1 model part).
7. **Docs**; close #17 with #10.
