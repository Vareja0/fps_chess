# Plan: one FirstPerson module for the client's duel state (architecture review candidate #1)

Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**First-person view**, updated: it starts fresh with each duel; **Prediction**,
**Smoothing**, **Interpolation**, **Muzzle**, **Casing**, **Trait**, **Arena**), plans
[smooth-own-movement](smooth-own-movement.md), [muzzle](muzzle.md) D3/D4, [bullet-effects](bullet-effects.md) D2–D5/D9,
[arena](arena.md) D5, [ramps](ramps.md) D7, [traits](traits.md) D12, [walk-dust](walk-dust.md) D6,
[lag-compensation](lag-compensation.md) D4. ADRs unchanged (client-only refactor; ADR-0002/0007 mirrors untouched).
Qn = the grilling questions (all answered "yes"); Rn = plan-review findings.

## Goal

The client's duel state stops being loose variables in `client/src/main.ts`. One pure module, `FirstPerson`
(`client/src/game/firstPerson.ts`), is created from the `enterDuel` effect and dropped when the duel ends; it owns
prediction, the camera feel, the own-feet dust tracker, the opponent's interpolation, the duel's arena, the own weapon
and trait, and turns own shots and impacts into plain draw data (this folds in review candidate #5: own-shot visuals and
impact timing, a small extension beyond moving state). **No behaviour change**: what the player sees, hears and sends
is the same as before, with two stated, invisible exceptions (D6: a stray snapshot after a duel ends is no longer drawn; a rejoined duel's first muzzle uses a zero camera feel instead of the pre-disconnect one, a few centimetres for one shot).

## Out of scope

`ClientMatch` (keeps its `myId` and `gunfire.mine`, Q5); board input (review candidate #4); splitting `GameScene` (#8);
the server; audio, HUD and menu modules (main.ts still calls them); any change to `Predictor`, `CameraFeel`, `BodyFeel`,
`Interpolator`, aim or arena maths.

## Decisions

| # | Decision |
| --- | --- |
| D1 | **Owns** (Q1): a `Predictor`, a `CameraFeel`, a `BodyFeel` (own feet, landing dust), an `Interpolator`, the arena (`boxes`, `ramps`), `weapon: WeaponKind`, `trait: Trait` (`traitFor(myPiece)`), the previous frame's camera feel (muzzle D4) and the own pulls fired since the last `shots` call. Takes in review candidate #5 (own-shot visuals, impact timing). |
| D2 | **Pure** (Q2): imports no `render/`, `ui/`, DOM or audio module. Every call returns plain data; `main.ts` applies it to `scene`, `hud` and `audio`. Scene-only facts it needs come in as arguments (the muzzle's camera-space offset). It may import `render/streak.ts` (`arrivalMs`; no imports, no Three.js) and `game/` modules (R7). |
| D3 | **Lifetime** (Q3, R1): `main.ts` holds `let duel: FirstPerson \| null = null`. `enterDuel` → `duel = new FirstPerson(setup)` (replacing any previous one, e.g. on a rejoin); `leaveDuel` and `resetGame` → `duel = null` (inside `leaveFirstPerson`, which keeps its scene/HUD/pointer-lock calls). A new duel never sees the previous one's state (a new object). `main.ts` loses `predictor`, `interp`, `cameraFeel`, `ownFeet`, `duelBoxes`, `duelRamps`, `fired`, `lastFeel`, `myWeapon`, `myTrait` (and `resetGame`'s `myTrait = null`). **Gates stay as today**: "in a duel" for inputs, the camera/landing block and the listener is still `match.myId !== undefined` (a dropped socket clears `myId` without `leaveDuel`, `ClientMatch.socketClosed`; `duel` survives until the rejoin's `enterDuel` replaces it). `duel` is only how state is reached: wherever today's code touched the moved state, the new code calls `duel?.…` with the same gate as before. |
| D4 | **Name** (Q4): `FirstPerson`, after the glossary's **First-person view** (one sentence added there, done). |
| D5 | **Interface** (`client/src/game/firstPerson.ts`): <ul><li>`constructor(setup: { arena: Arena; weapon: WeaponKind; myPiece: PieceKind; spawnPos: Vec3 })`: predictor reset to `spawnPos` with the arena and trait set; feel, feet and interpolation fresh; the **stored feel** (the whole `Feel` the last `frame` call returned) starts at `{ offsetY: 0, roll: 0, fovDelta: 0 }` (R5).</li><li>`readonly weapon`, `readonly trait`.</li><li>`snapshot(entities, tick, me: MotionState \| null, ackSeq)`: pushes to the interpolator; reconciles when `me` is given (main.ts builds `me` from the own entity as today).</li><li>`resumed()`: drops pending inputs.</li><li>`seen(now): { entities, tick }`: the interpolated sample.</li><li>`hold()`; `apply(input, pulled: boolean)`: one tick; a pulled trigger records `{yaw, pitch}`.</li><li>`get motion(): MotionState` (the predictor's state, for the trait HUD and sounds); `drawn(alpha): Vec3`.</li><li>`get pending(): number`: pulls recorded since the last `shots`.</li><li>`shots(alpha, yaw, pitch, muzzleOffset: Vec3): OwnShots \| null`: null when nothing was pulled; else `{ count, muzzle, tracers: { from, dir, length }[] }` and clears the record. `muzzleOffset` is `scene.muzzleCameraSpace(now)` taken **after** `scene.kick(now)` (muzzle D3). Eye = drawn feet + `EYE_HEIGHT` + the stored feel's `offsetY`; muzzle = eye + `cameraSpaceToWorld(yaw, pitch, stored feel's roll, muzzleOffset)` (muzzle D4: `shots` runs before this frame's `frame`, so the stored feel is the previous frame's) (R4). Per pull: the shotgun's `shotgunPattern(yaw, pitch)` dirs, else `[aimDir(yaw, pitch)]`; each length `ownTracerLength(muzzle, dir, boxes, ramps)`.</li><li>`frame(alpha, yaw, dtMs): { feet: Vec3; feel: Feel; landing: number \| null }`: steps the camera feel (`cameraFeel.update(motion, yaw, dtMs)`, stored as the previous feel for the next `shots`) and the own feet (`ownFeet.update(feet, yaw, onGround, dtMs)`), `feet = drawn(alpha)`.</li><li>`eye(alpha): Vec3`: drawn feet + `EYE_HEIGHT` + the stored feel's `offsetY` (the audio listener; called after this frame's `frame`, as today).</li><li>`impact(e, rttMs)` = `impactTiming(e, rttMs, boxes, ramps)`.</li><li>Free function `impactTiming(e: { length, mine, origin, dir, onWorld: boolean }, rttMs, boxes, ramps): { delayMs; surface }`: `arrival = arrivalMs(length)`; `delayMs = mine ? max(0, arrival − rttMs) : arrival`; `surface = onWorld ? surfaceAt(origin, dir, length, boxes, ramps) : null` (bullet-effects D3/D5). With no duel (an `impact` effect after `leaveDuel`), main.ts calls `impactTiming(e, rttMs, [], [])`: today's empty `duelBoxes`/`duelRamps`, so a downward shot still finds the floor (R2).</li></ul> |
| D6 | **Order kept** (no behaviour change): per frame, in `main.ts`: `seen = duel?.seen(now) ?? { entities: [], tick: 0 }` (not gated on `myId`, as `interp.sample` wasn't); the tick loop as today (`frameFor` with `inDuel: match.myId !== undefined`; `none` → `duel?.hold()`; else `duel?.apply(input, match.pull(...))` (when `myId` is defined `duel` is non-null: `enterDuel` is emitted in the same step that sets `_myId`, `clientMatch.ts` `enterDuel`; `?.` keeps a mismatch harmless rather than throwing) + send with `view_tick: seen.tick`); then `const n = duel?.pending ?? 0`; if `n > 0`: `scene.kick(now)`, `shots = duel.shots(alpha, yaw, pitch, scene.muzzleCameraSpace(now))`, flash, one casing per `shots.count`, tracers with `duel.weapon`; `shotsThisFrame = n` for the sounds (R6); then `scene.sync`; then if `match.myId !== undefined && duel`: `duel.frame(...)` → `scene.setView`, landing dust; then sounds (listener `duel.eye(alpha)` under the same gate, `own` from `duel.motion` / `duel.drawn(alpha)`, `trait: duel?.trait ?? null`); then HUD (`traitHud(duel.trait, duel.motion.ability)` when the duel HUD shows and `duel` exists). Messages: `snapshot` → main.ts keeps `serverTick = msg.tick` and the own-entity lookup, then `duel?.snapshot(...)` (reconcile only when the own entity is found, as today); `resumed` → `duel?.resumed()`. **One intended difference** (R3): a snapshot arriving with no `duel` (after `leaveDuel`) is dropped; before, it was pushed to the interpolator and its entities drawn by `scene.sync` on the board view until the next duel cleared it: a latent bug, now gone. Its reconcile is dropped too (harmless: no prediction runs outside a duel). |
| D7 | **Docs**: this plan; GLOSSARY (done); `docs/architecture/README.md`: the client rows (local prediction, main.ts) name `game/firstPerson.ts` as the owner of the duel's own-player state. No ADR (internal, reversible). |

## Expected behaviours (tests, `client/src/game/firstPerson.test.ts`, real collaborators, no mocks)

Arena fixture: one wall box across the aim line 5 m ahead of the spawn (`min [-5,0,-6]`, `max [5,4,-5]` for a spawn at the
origin facing −z), no ramps.

- F1 (D5): a new `FirstPerson` stands at its spawn: `drawn(1)` equals `spawnPos`; `trait` is `traitFor(myPiece)`; `weapon` as given.
- F2 (D3, R5): two duels in a row: walk the first one forward for 30 ticks, fire, step the feel (`frame(1, 0, 16)` each tick); a new `FirstPerson` from a second setup (another spawn, arena, weapon, piece) stands at its spawn, has no pending shots (`shots(...)` is null), its first `frame(1, 0, 16)` feel equals a fresh `CameraFeel`'s first `update(motion, 0, 16)`, its first `shots` (after one pull, offset `[0,0,0]`, yaw/pitch 0) has the muzzle exactly at spawn + `EYE_HEIGHT` (stored feel zero), and its `seen(now)` has no entities.
- F3 (D5): `apply(input, true)` once with the pistol, aiming at the wall: `shots(...)` gives `count` 1 and one tracer whose length ends at the wall (≈ distance from the muzzle to z = −5 along the aim, ±0.05); a second `shots` call is null.
- F4 (D5): the shotgun: one pull gives `count` 1 and 8 tracers whose dirs equal `shotgunPattern(yaw, pitch)`.
- F5 (D5): two pulls before one `shots` call: `count` 2, tracers for both aims.
- F6 (D5): the muzzle uses the previous frame's feel: after a `frame` whose feel has `offsetY = o`, the next `shots` muzzle's y = drawn y + `EYE_HEIGHT` + o + the rotated offset's y (offset `[0,0,0]` → exactly drawn y + EYE_HEIGHT + o).
- F7 (D5): `impact` of an own shot, `length` L, `rttMs` 40: `delayMs = max(0, arrivalMs(L) − 40)`; an enemy's: `arrivalMs(L)`; `onWorld` against the wall gives a surface, `onWorld: false` gives null.
- F8 (D5): `snapshot` with the own motion reconciles: after `snapshot(entities, 5, me, ack)` with `me.pos` 1 m away from the prediction and no pending inputs, `drawn(1)` equals `me.pos`.
- F9 (D5, R7): `snapshot` then `seen(now)` returns those entities (interpolator path). Resume: apply 3 inputs that move forward, then `resumed()`, then `snapshot` with `me` at the spawn and an ack older than those inputs: `drawn(1)` equals `me.pos` (the dropped inputs are not replayed).
- F3/F5 also assert `pending` is 0 after `shots`.
- F11 (D5): a landing: drop from 2 m (apply neutral inputs until on the ground), calling `frame` each tick: exactly one `frame` call returns a non-null `landing`, the others null.
- F10 (D5, R2): `impactTiming` with empty arena: a downward `onWorld` shot still gets the floor surface; `FirstPerson.impact` equals `impactTiming` with its arena.

main.ts has no test (adapter); checked by `npm run build` and by eye: a duel plays as before (move, fire pistol and shotgun at a wall, tracers stop there, impacts land, trait HUD, landing dust, sounds), then a second duel starts clean, and after leaving a duel no stray piece is drawn on the board.

## Edge cases

- `shots` with no pulls → null. main.ts checks `pending > 0` first, because it must kick before reading the muzzle offset (muzzle D3); no pulls → no kick, flash or casing, as today.
- A `leaveDuel` with pulls still recorded: dropped with the object (before: `fired` was drained the same frame; no change visible).
- `frame` with `dtMs` 0 (paused) leaves the feel frozen, as `CameraFeel` does.

## Affected files

- New `client/src/game/firstPerson.ts`, `client/src/game/firstPerson.test.ts`.
- `client/src/main.ts`: uses `FirstPerson`; drops the moved variables, `leaveFirstPerson`'s resets and `resetGame`'s `myTrait = null`.
- `docs/architecture/README.md`, GLOSSARY (done).

## Implementation order

1. `FirstPerson` with construction, prediction and snapshots (F1, F2 partly, F8, F9).
2. Own shots (`pending`, `shots`), the feel/frame/eye, and `impact`/`impactTiming` (F2 rest, F3–F7, F10).
3. `main.ts`, in three builds (R8): (a) enter/leave/reset/snapshot/resumed wiring; (b) the tick loop and the shots block; (c) the frame/sound/HUD blocks, then delete the moved variables. `npm run build` + `npm test` after each; check by eye at the end. Done as one edit instead: the three parts share the moved variables, so a part-switched main.ts would hold the duel state twice; typecheck, `npm test` and `npm run build` after it.
4. Docs.
