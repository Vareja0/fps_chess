# Plan: movement game feel in duels

Issue: #19. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Duel**, **Duelist**, **Input frame**, **Snapshot**,
**Prediction**, **Interpolation**, **Smoothing**, **Tick**), [ADR-0001](../adr/0001-authoritative-rust-server-fixed-tick.md),
[ADR-0002](../adr/0002-threejs-client-with-hand-mirrored-protocol.md), [ADR-0007](../adr/0007-stateful-shared-movement-step.md),
plans [smooth-own-movement](smooth-own-movement.md) (SO-), [capture-duel](capture-duel.md) (CD-).

## Goal

Duel movement with weight and a jump: acceleration and friction instead of instant velocity, a jump with gravity
and reduced air control, all in the shared deterministic step (server authority, exact client prediction), plus
cosmetic first-person camera feel (head bob, landing dip, strafe roll, FOV kick).

## Out of scope

Crouch, slide, sprint, dodge (piece traits are #14); sounds (no audio system yet); arena obstacles (#9); per-piece
hitboxes.

## Decisions

| # | Decision |
| --- | --- |
| D1 | Movement constants (Q1, _tuning_), in `shared/src/movement.rs` and mirrored in `client/src/game/movement.ts`: `MAX_SPEED = 8` m/s (was `PLAYER_SPEED`), `GROUND_ACCEL = 60` m/s², `GROUND_FRICTION = 50` m/s², `AIR_ACCEL = 15` m/s², `JUMP_SPEED = 6.5` m/s, `GRAVITY = 20` m/s², `ARENA_HALF_SIZE = 30` (unchanged). |
| D2 | `MoveState { pos: [f32;3], vel: [f32;3], on_ground: bool }`; spawn state: spawn position, zero velocity, on the ground. `step(state, input, dt) -> MoveState` (replaces the stateless `step`), in this order: (1) wish direction from yaw and the clamped axes, normalised to length ≤ 1 as today; target horizontal velocity = wish × `MAX_SPEED`. (2) Horizontal velocity: on the ground with no input (wish length < 1e-6), reduce its speed by `GROUND_FRICTION × dt` towards 0 (never past 0); otherwise move it towards the target by at most `accel × dt` (`GROUND_ACCEL` on the ground, `AIR_ACCEL` in the air), as a vector step capped at the remaining difference; in the air with no input, horizontal velocity is kept. (3) Jump: if `input.jump` and on the ground, `vel.y = JUMP_SPEED` and on_ground becomes false. (4) Gravity: if not on the ground, `vel.y -= GRAVITY × dt`. (5) `pos += vel × dt` (semi-implicit Euler). (6) Ground at y = 0: if `pos.y <= 0` and `vel.y <= 0`, then `pos.y = 0`, `vel.y = 0`, on the ground. (7) Walls: x and z clamped to ±`ARENA_HALF_SIZE`; a clamped axis' velocity component is set to 0. |
| D3 | Jump input (Q5): `InputFrame` gains `jump: bool` (`#[serde(default)]`). The client sends it on exactly one frame per Space press (a `Latch`, like R); dropped like R when it can't play. Holding Space does not hop again. |
| D4 | Wire (Q6): `EntityState` gains `vel: [f32;3]` and `on_ground: bool`. The client reconciles its own player from the server's full `MoveState` and replays unacknowledged inputs with `step`. Remote players interpolate `pos` as today (y included). |
| D5 | Hitbox and eye move with the body (Q4): hitscan already uses the body's `pos` (feet, y included); no size change. |
| D6 | Server: the duel's body keeps a `MoveState` (in the ECS `Transform` → `Body { state, yaw }`), applied per input with `step`; spawns start on the ground at rest. Non-finite frames are still dropped (incl. `jump`). |
| D7 | Client prediction (`Predictor`) holds a `MoveState` instead of a position; `prev`/`drawn` smoothing (SO-D1/D2) blends positions as today; `reset(spawn)` = rest on the ground; `reconcile(serverState, ack)`. |
| D8 | Camera feel (Q7), client only, a pure `client/src/game/cameraFeel.ts` stepped once per rendered frame with `(state, dtMs)` returning `{ offsetY, roll, fovDelta }`: head bob `0.04 m × sin(phase)` where the phase advances by `2π × 1.8 Hz × dt × (ground speed / MAX_SPEED)` and the amplitude is scaled by ground speed / MAX_SPEED (0 in the air); landing dip: on the first frame on the ground after being in the air, `dip = min(0.08, 0.008 × fall speed)` (fall speed = `-vel.y` of the last airborne state seen), recovering linearly to 0 over 150 ms; offsetY = bob − dip. Strafe roll: `-2° × (sideways speed / MAX_SPEED)` (sideways = velocity along the camera's right), eased: each frame moves 20% of the way to the target. FOV kick: `+3° × (horizontal speed / MAX_SPEED)`, eased the same. Applied in `scene.setView` (camera y offset, z-roll) and the camera FOV (base 75°); reset at duel start and when leaving first person. |
| D9 | ADR-0007 records the stateful step and the f32 (server) / f64 (client) tolerance. Tests compare positions with tolerances. |
| D10 | `docs/game-design.md` gets a short "Movement" section (momentum, jump, no sprint/crouch until traits). |

## Expected behaviours (test cases)

Shared step (`shared/src/movement.rs`, Rust; the same cases mirrored in `client/src/game/movement.test.ts`), dt = 1/30:

- M1. Acceleration: from rest, forward held → horizontal speed 2, 4, 6, 8 after ticks 1–4, then stays 8.
- M2. Friction: from 8 m/s forward on the ground, no input → speed 6.333, 4.667, 3, 1.333, 0 after ticks 1–5; never negative.
- M3. Turning carries momentum: at 8 m/s forward, input strafing right → after 1 tick the velocity has a rightward component and still a forward one (not instant).
- M4. Jump arc: from rest on the ground, one jump frame then nothing → leaves the ground on tick 1; apex height within [0.90, 1.10] m (≈ 0.95 with semi-implicit Euler); lands (on_ground, y = 0, vel.y = 0) on tick 19 (± 1).
- M5. Jump only from the ground: a jump frame in the air does not change vel.y beyond gravity.
- M6. Air control: in the air from rest, forward held for 6 ticks → horizontal speed 3 (15 × 0.2), lower than on the ground.
- M7. No air friction: in the air at 8 m/s, no input → horizontal speed still 8 one tick later.
- M8. Walls: at x = 29.9 moving +x at 8 m/s → x = 30 and vel.x = 0.
- M9. Diagonal input is not faster: forward + strafe held for 10 ticks → speed 8 (± 1e-4).
- M10. Oversized axes are clamped (as today).

Protocol (`shared/src/protocol.rs`):

- P1. Input JSON without `jump` parses as `jump: false`; with `"jump":true` → true.
- P2. A player `EntityState` serialises with `"vel":[…]` and `"on_ground":true`.

Duel / match (server):

- G1. A forward input frame moves the body by the acceleration (2/30 m after one tick, not 8/30); the existing #7/#8 tests that walk are updated to the new numbers.
- G2. A jump frame lifts the body: snapshots show y > 0 and `on_ground: false`, then back to y = 0, `on_ground: true` about 20 ticks later.
- G3. Hitscan follows the body (`hits()` already uses the target's `pos.y`): a duel-level test where a flat shot at standing chest height (1.0 m) misses a target lifted 1.5 m (body 1.5–3.3 m) → miss; at y = 0 → hit.

Client (Vitest):

- C1. `Predictor` with state: apply forward 4 ticks → speed 8; `reconcile` from a server state with velocity replays and keeps velocity; `drawn` still blends positions.
- C2. `Latch` reused for Space: one jump frame per press (controls wiring: manual).
- F1. `cameraFeel`: at rest on the ground → offsetY 0, roll 0, fovDelta 0; walking at full speed for 0.25 s → offsetY oscillates within ±0.04; strafing right at full speed → roll approaches −2° (after 30 frames within 0.1°); full speed → fovDelta approaches +3°; landing from fall speed 6.5 → dip 0.052 then 0 after 150 ms; dip capped at 0.08.
- Manual: walking ramps up and slides to a stop; jump arc feels right; bob/dip/roll/FOV subtle; remote opponent's jumps look smooth; no rubber-banding at 60+ Hz.

## Edge cases

- Landing and jumping on the same tick: a jump frame on the landing tick is ignored if the landing happens at step (6) after (3); the next press works (on_ground true at the start of that tick).
- Paused duel: no steps; state frozen (velocity kept) and resumed as is.
- Rejoin: the server state is authoritative; the client's spawn reset is corrected by the first snapshot (incl. velocity).
- Non-finite frames: dropped (no `jump` either).
- f32/f64 drift between server and client: reconciled every snapshot (ADR-0007).

## Affected files

- `shared/src/movement.rs` (state step + tests), `shared/src/protocol.rs` (`jump`, `vel`, `on_ground`); `client/src/game/movement.ts` (+ new test), `client/src/net/protocol.ts`.
- `server/src/game/duel/mod.rs`, `duel/components.rs` (body state), duel/match tests.
- `client/src/game/prediction.ts` (+ tests), `client/src/input/controls.ts` (Space latch), `client/src/game/cameraFeel.ts` (new) + test, `client/src/render/scene.ts` (`setView` offset/roll/FOV), `client/src/main.ts` (wiring).
- Docs: `docs/game-design.md` (Movement), `docs/architecture/README.md`, `CLAUDE.md` (mirror line mentions state).

## Implementation order

Each slice: tests first, all suites, clippy/fmt, `npm run build`, commit.

1. **Rust state step**: `MoveState`, new `step`, constants: M1–M10 (old stateless `step` kept as a thin wrapper until slice 3 so the server still builds).
2. **TS mirror**: same cases in `movement.test.ts`.
3. **Protocol + server**: `jump`, `vel`, `on_ground`; duel bodies on `MoveState`; old wrapper removed; walking tests updated: P1, P2, G1–G3.
4. **Client prediction + jump key**: `Predictor` on state, reconcile from full state, Space latch: C1, C2.
5. **Camera feel**: `cameraFeel.ts` + `setView` wiring: F1.
6. **Docs**.
