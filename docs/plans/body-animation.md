# Plan: body animation — the opponent's piece hops, leans and squashes as it moves

Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Body animation**, added in slice 1; **Interpolation**, **Motion
state**), plans [duel-view](duel-view.md) D1 (the opponent drawn as its piece), [movement-feel](movement-feel.md) D8
(the same cosmetic, pure, per-frame approach for the own camera), [hide-enemy-state](hide-enemy-state.md) (the enemy's
trait is hidden, so it cannot drive the animation).
Qn = the grilling questions (all answered "yes"); Rn = plan-review findings.

## Goal

The opponent's piece in a duel no longer glides like a statue: it hops while it walks, leans into its motion,
stretches as it rises and squashes when it lands.

## Out of scope

Idle animation; per-piece styles (a galloping knight); trait effects (the enemy's trait state is hidden); board-view
piece moves (they already slide); any server or shared change.

## Decisions

| # | Decision |
| --- | --- |
| D1 | **Motions** (Q1): hop-walk, lean, squash/stretch. Nothing when standing still on the ground. |
| D2 | _Superseded by plan [hitbox-pose](hitbox-pose.md) and ADR-0011 (#56): the pose is now server state and moves the hitbox._ **Cosmetic** (Q2): applied to a pose group inside the body; the outer group keeps the exact drawn position and yaw, so the server's hitbox is unchanged. Accepted: the drawn piece may sit up to ≈ 0.3 m outside the hitbox at full lean (10° over 1.8 m) or 0.10 m above it mid-hop. No client code raycasts the duel body (the only raycast picks board pieces). Caps: hop `HOP_HEIGHT` 0.10 m, lean `MAX_LEAN` 10°, squash/stretch 12% of the height (`MAX_SQUASH` = `MAX_STRETCH` = 0.12). Volume is kept: `scaleXZ = 1 / sqrt(scaleY)`. |
| D3 | **Hop** (Q1): on the ground, a phase advances by `π · HOP_HZ · dt · speed01` (`HOP_HZ` 2.5 hops/s at `MAX_SPEED`; one hop per π of phase); `offsetY = HOP_HEIGHT · speed01 · |sin(phase)|`, never below 0. In the air the hop is 0; the phase resets to 0 on landing (no mid-hop pop). `speed01 = min(1, hypot(vx, vz) / MAX_SPEED)` with `(vx, vz)` the eased horizontal velocity of D6. |
| D4 | **Lean** (Q1): target `forward = MAX_LEAN · fwd / MAX_SPEED`, `right = MAX_LEAN · side / MAX_SPEED`, each clamped to ±`MAX_LEAN`, where `fwd`/`side` are the same eased horizontal velocity (D6) along the body's facing (`(-sin yaw, -cos yaw)`) and its right (`(cos yaw, -sin yaw)`). The lean eases to its target like the camera feel: each 60 Hz frame closes 20% of the gap at any frame rate (`k = 1 − 0.8^(dtMs / (1000/60))`). The double smoothing (velocity, then lean) is intended: a softer lean, ≈ 100 ms lag, cosmetic. Positive `forward` tips the top forward; positive `right` tips it right. |
| D5 | **Squash/stretch** (Q1, R1, R6): vertical speed `vy` is the **raw** per-frame `Δy / dt` (not eased). Airborne: `scaleY = 1 + MAX_STRETCH · clamp(vy / JUMP_SPEED, 0, 1)` (1 while falling; a squash in progress is not shown, and the next landing replaces it), and `fallSpeed = max(0, −vy)` is saved each airborne frame. Landing (airborne → on ground): squash `min(MAX_SQUASH, SQUASH_PER_FALL_SPEED · fallSpeed)` (`SQUASH_PER_FALL_SPEED` 0.015 per m/s) replacing any earlier one, recovering linearly over `SQUASH_RECOVERY_MS` 150 ms; the landing frame shows the full squash (its own Δy does not touch `fallSpeed`). On the ground, Δy (ramps, steps) does not stretch or squash. |
| D6 | **Horizontal input** (Q3): the drawn (interpolated) motion, not the snapshot's `vel`: the horizontal velocity estimate eases towards `Δpos / dt` with the same `k`. `onGround` is the drawn entity's (it steps with the later snapshot rather than interpolating, so a landing squash may start up to ≈ 100 ms before the drawn feet touch down; accepted, cosmetic). After a stall the caller's 100 ms cap can overstate the speed of a sub-2 m move; harmless, `speed01` and the lean are clamped. The first update (no previous position) records the position and returns the identity pose. |
| D7 | **Teleport guard** (Q5, R4): a frame whose drawn move is longer than (`>`) `TELEPORT_M` 2 m (3D) is treated as a frame **with the previous frame's velocity**: the horizontal estimate is not updated, `vy` keeps its previous value, everything else (phase, lean easing, `onGround`, squash) steps as usual; the new position becomes the previous one. So the pose equals the pose the same frame would have had without the jump. A 100 ms stall at dash speed (20 m/s) or a blink can trip it; harmless. |
| D8 | **Shape** (Q4, R2): `client/src/game/bodyFeel.ts`, pure: `class BodyFeel` with `update(pos: Vec3, yaw, onGround, dtMs): BodyPose` and `reset()`; `BodyPose = { offsetY, forward, right, scaleY, scaleXZ }`. `dtMs <= 0` (paused, a repeated timestamp) records `pos` as the previous position and returns the last pose unchanged (velocity, phase, squash untouched), so resuming after a pause shows no spike. The caller caps `dtMs` at 100 ms. |
| D9 | **Wiring** (R3): `duelBody` returns outer group (positioned, `y = TILE_TOP` until the first sync) > pose group (origin at the feet, identity) > the `scaleToHeight` group; the pose group is `outer.userData.pose`. With the pose at identity the body is unchanged (existing `meshes.test.ts` height / `min.y` checks hold). `Scene` keeps `feels: Map<NetId, BodyFeel>`, created with a mesh, deleted with it (in `sync`'s removal loop and `dropBodies`). `Scene.sync(entities, skip, dtMs = 0)` steps each body's feel with `e.pos`, `e.yaw`, `e.on_ground` and applies it with the pure `applyBodyPose(body, pose)` (`meshes.ts`): pose group `position.y = offsetY`, `rotation.x = −forward`, `rotation.z = −right`, `scale = (scaleXZ, scaleY, scaleXZ)`. `main.ts` computes the capped step `Math.min(100, now − frameStart)` (0 while paused) once, before `scene.sync`, and uses it for both `sync` and the camera feel. |
| D10 | **Docs**: this plan, glossary term **Body animation** (avoid: smoothing, which is the own player). No ADR (cosmetic, client-only, easy to reverse). |

## Expected behaviours (tests, `client/src/game/bodyFeel.test.ts`, 60 fps unless stated)

- B1 (D1): standing still on the ground for 1 s: every pose is the identity `{ offsetY 0, forward 0, right 0, scaleY 1, scaleXZ 1 }`.
- B2 (D3): walking at `MAX_SPEED` on the ground for 2 s: `offsetY` stays in [0, 0.10]; over the last 1 s (speed settled) it peaks above 0.09 and touches down 2–3 times (local minima below 0.01, i.e. hop nodes; a 60 fps frame is always within 0.0065 of a node).
- B3 (D3): walking at half speed, over the last 1 s of 2 s the peak is in [0.04, 0.055].
- B4 (D4): walking forward (along the facing) at full speed for 1 s: `forward` settles at `MAX_LEAN` (±1%), `|right|` < 1e-6; walking to the body's right: `right` at `MAX_LEAN`, `|forward|` < 1e-6; the same walk forward at 30 and 144 fps settles at the same value (±1%).
- B5 (D5): standing, then airborne rising at `JUMP_SPEED` (y += 6.5·dt per frame) for 5 frames: from the first airborne frame `scaleY` = 1.12 (±1e-9), `scaleXZ` = 1/sqrt(1.12), `offsetY` 0; then falling: `scaleY` 1.
- B6 (D5): airborne falling at a constant 8 m/s for 10 frames, then a grounded frame: landing frame `scaleY` = 0.88 (±1e-9; 0.015 · 8 = 0.12); one further 75 ms step: 0.94 (±0.005); another 75 ms step: exactly 1. Falling at 20 m/s: landing `scaleY` still 0.88. Falling at 4 m/s: 0.94.
- B7b (D3): landing while walking after 5, 7, 9 or 11 airborne frames: the landing frame's `offsetY` < 0.015 (the hop restarts).
- B7 (D5): mid-recovery jump: landing squash, 2 frames later airborne rising → `scaleY` > 1 (squash cleared); landing again after a 4 m/s fall → 0.94 (replaced).
- B8 (D5): walking up a ramp (on ground, y rising 2 m/s) for 1 s: `scaleY` stays 1.
- B9 (D7): two runs walking at full speed for 1 s; in one, a frame jumps 5 m sideways (and 1 m up) and the walk continues from there: every pose of both runs is equal (±1e-9).
- B10 (D8): `dtMs = 0` on the first call and later returns the previous pose unchanged, never NaN; walking, then 30 `dtMs = 0` frames during which the body moves 1.5 m, then walking resumes from there (the first resumed Δpos measured from the last paused position): the resumed poses match a run with no pause and the same per-frame moves (±1e-9).
- B11 (D2): 20 s of seeded random walking, turning, jumping, landing and teleports at random steps (30, 60, 144 fps, 100 ms and 0): every pose is finite, `offsetY` ∈ [0, 0.10], `|forward|`, `|right|` ≤ `MAX_LEAN`, `scaleY` ∈ [0.88, 1.12], `scaleXZ` = 1/sqrt(`scaleY`).
- B12 (D8): `reset()` after walking, then standing still: the identity pose.
- B13 (D9, `client/src/render/meshes.test.ts`): `duelBody` has a pose group in `userData.pose`; a 12% squash lowers the body's height by 12% with the feet kept at `TILE_TOP`; `applyBodyPose` lifts the body by `offsetY`, tips the top towards −z for `forward` > 0 and towards +x for `right` > 0, and widens it when squashed.

## Edge cases

- First update for a new body: identity pose (D6).
- Pause: `dtMs` 0, pose frozen, no spike after (B10).
- Opponent body dropped (duel ends, disconnect, chess set loads): its feel is deleted with it.

## Affected files

`client/src/game/bodyFeel.ts` (new), `client/src/game/bodyFeel.test.ts` (new), `client/src/render/meshes.ts`
(`duelBody`), `client/src/render/meshes.test.ts`, `client/src/render/scene.ts` (`sync`), `client/src/main.ts`,
`GLOSSARY.md`, this plan.

## Slices

1. Glossary; B1–B12 red → `BodyFeel` → green.
2. B13 red → `duelBody` pose group, `applyBodyPose` → green; `Scene` feels + `sync(dtMs)`; `main.ts` hoisted step; build (the `Scene` map lifecycle and the `main.ts` step have no automated test beyond the build).
