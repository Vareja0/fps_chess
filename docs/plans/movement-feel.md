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
| D2 | **Motion state** (glossary) `MotionState { pos: [f32;3], vel: [f32;3], on_ground: bool }`; spawn state: spawn position, zero velocity, on the ground. `step(state, input, dt) -> MotionState` (replaces the stateless `step`), in this order: (1) wish direction from yaw and the clamped axes, normalised to length ≤ 1 as today; target horizontal velocity = wish × `MAX_SPEED`. (2) Horizontal velocity: on the ground with no input (wish length < 1e-6), reduce its speed by `GROUND_FRICTION × dt` towards 0 (never past 0); otherwise move it towards the target by at most `accel × dt` (`GROUND_ACCEL` on the ground, `AIR_ACCEL` in the air), as a vector step capped at the remaining difference; in the air with no input, horizontal velocity is kept. (3) Jump: if `input.jump` and on the ground **at the start of the tick** (a press on the landing tick itself is lost: the latch already spent it), `vel.y = JUMP_SPEED` and on_ground becomes false. (4) Gravity: if not on the ground, `vel.y -= GRAVITY × dt`. (5) `pos += vel × dt` (semi-implicit Euler). (6) Ground at y = 0: if `pos.y <= 0` and `vel.y <= 0`, then `pos.y = 0`, `vel.y = 0`, on the ground. (7) Walls: x and z clamped to ±`ARENA_HALF_SIZE`; a clamped axis' velocity component is set to 0. |
| D11 | **Every running-duel tick sends a frame.** A *running duel* here = own body known (`myId` set), socket open, not paused; the pointer lock only decides real vs neutral. The per-tick decision is a pure `frameFor({ inDuel, open, paused, locked })` → `"real" | "neutral" | "none"` in `game/movement.ts` (C4). The server steps a body only when an input frame arrives (unchanged), so the client sends exactly one frame per tick while in a running duel and connected: a real one while the pointer is locked, a neutral one while unlocked (axes 0, fire false, reload false, jump false, current yaw/pitch). Physics (gravity, friction) therefore keeps running on both sides in lockstep; nobody hovers. No frames while paused or outside a duel (the client calls `hold()` then; the server does not step). A stalled client's body freezes until it is marked away (accepted). |
| D3 | Jump input (Q5): `InputFrame` gains `jump: bool` (`#[serde(default)]`). The client sends it on exactly one frame per Space press (a `Latch`, like R); dropped like R when it can't play (neutral frames carry `jump: false`). Holding Space does not hop again. |
| D4 | Wire (Q6): `EntityState` gains top-level `vel: [f32;3]` and `on_ground: bool` (no serde default: server and client deploy together). The client reconciles its own player from the server's full `MotionState` and replays unacknowledged inputs with `step`. Remote players interpolate `pos` as today (y included). |
| D5 | Hitbox and eye move with the body (Q4): hitscan already uses the body's `pos` (feet, y included); no size change. |
| D6 | Server: the duel's body keeps a `MotionState` (in the ECS `Transform` → `Body { state, yaw }`), applied per input with `step`; spawns start on the ground at rest. A frame failing the existing finite check (on the four floats) is acknowledged and stepped as a **neutral** input (axes 0, no jump, yaw kept), so gravity and friction never skip a tick; the client never produces such frames, so its prediction agrees. |
| D7 | Client prediction (`Predictor`) holds a `MotionState` (`predictor.state`, the latest tick's state) instead of a position; `prev`/`drawn` smoothing (SO-D1/D2) blends positions as today; `reset(spawnPos)` = at rest on the ground there (duel start, rejoin); `dropPending()` clears unacknowledged inputs and keeps the state (resume after a pause, leaving first person: replaces today's `reset(predictor.pos)` calls); `reconcile(serverState, ack)`. |
| D8 | Camera feel (Q7), client only, a pure `client/src/game/cameraFeel.ts` `CameraFeel.update(state: MotionState, yaw, dtMs)` (fed with `predictor.state`), once per rendered frame, returning `{ offsetY` (metres), `roll` (radians), `fovDelta` (degrees) `}`: head bob `0.04 m × sin(phase)` where the phase advances by `2π × 1.8 Hz × dt × (ground speed / MAX_SPEED)` and the amplitude is scaled by ground speed / MAX_SPEED (0 in the air); landing dip: on the first frame on the ground after being in the air, `dip = min(0.08, 0.008 × fall speed)` (fall speed = `-vel.y` of the last airborne state seen), recovering linearly to 0 over 150 ms; offsetY = bob − dip. Strafe roll: target `-2° × (sideways speed / MAX_SPEED)` in radians (sideways = velocity along the camera's right `[cos yaw, 0, −sin yaw]`); FOV kick: target `+3° × (horizontal speed / MAX_SPEED)`; both eased frame-rate independently: `value += (target − value) × (1 − 0.8^(dtMs / 16.67))`. Applied in `scene.setView` (camera y offset, z-roll; rotation order is already YXZ) and the camera FOV (base 75°, `updateProjectionMatrix()` when it changes); `CameraFeel.reset()` and FOV back to 75° at duel start and when leaving first person. |
| D9 | ADR-0007 records the stateful step and the f32 (server) / f64 (client) tolerance. Tests compare positions with tolerances. |
| D10 | `docs/game-design.md` gets a short "Movement" section (momentum, jump, no sprint/crouch until traits). |

## Expected behaviours (test cases)

Shared step (`shared/src/movement.rs`, Rust; the same cases mirrored in `client/src/game/movement.test.ts`), dt = 1/30:

- M1. Acceleration: from rest, forward held → horizontal speed 2, 4, 6, 8 after ticks 1–4, then stays 8.
- M2. Friction: from 8 m/s forward on the ground, no input → speed 6.333, 4.667, 3, 1.333, 0 after ticks 1–5; never negative.
- M3. Turning carries momentum: at 8 m/s forward (yaw 0, vel (0,0,−8)), input strafe right only → after 1 tick forward speed ≈ 6.586 and rightward ≈ 1.414 (step of 2 m/s along the difference).
- M4. Jump arc: from rest on the ground, one jump frame then nothing → leaves the ground on tick 1; apex height within [0.90, 1.10] m (≈ 0.95 with semi-implicit Euler: the nine rising ticks sum to 28.5/30 m); lands (on_ground, y = 0, vel.y = 0) on tick 19.
- M5. Jump only from the ground: a jump frame in the air does not change vel.y beyond gravity; a jump frame on the landing tick (tick 19 of M4) does not jump (on_ground was false at the tick's start); the next tick's jump frame does.
- M6. Air control: in the air from rest, forward held for 6 ticks → horizontal speed 3 (15 × 0.2), lower than on the ground.
- M7. No air friction: in the air at 8 m/s, no input → horizontal speed still 8 one tick later.
- M8. Walls: from state pos (29.9, 0, 0), vel (8, 0, 0), on the ground, input strafe +x (yaw 0) → x = 30 and vel.x = 0.
- M9. Diagonal input is not faster: forward + strafe held for 10 ticks → speed 8 (± 1e-4).
- M10. Oversized axes are clamped (as today).

Protocol (`shared/src/protocol.rs`):

- P1. Input JSON without `jump` parses as `jump: false`; with `"jump":true` → true.
- P2. A player `EntityState` serialises with `"vel":[…]` and `"on_ground":true`.

Duel / match (server):

- G1. A forward input frame moves the body by the acceleration (2/30 m after one tick, not 8/30); the existing #7/#8 tests that walk are updated to the new numbers.
- G2. A jump frame lifts the body: snapshots show y > 0 and `on_ground: false`, then back to y = 0, `on_ground: true` on the 19th tick after the jump.
- G3. Hitscan follows the body: `combat.rs` `hits()` test: shooter at (0,0,0) aiming at (0,1.0,−5) (pitch from the eye to 1.0 m) hits a target at (0,0,−5) and misses one at (0,1.5,−5) (body 1.5–3.3 m). Duel-level: after a jump frame, the snapshot's body y equals the motion-state y after one step (≈ 0.194).
- G4. Neutral frames keep physics running: a duel test where a body jumps then gets only neutral frames lands on tick 19 like M4.

Client (Vitest):

- C1. `Predictor` with state: apply forward 4 ticks → `state` speed 8; `reconcile` from a server state with velocity replays and keeps velocity; `drawn` still blends positions; `dropPending()` keeps position and velocity and forgets unacked inputs (a later reconcile replays none of them); `reset(spawn)` → at rest on the ground.
- C3. Neutral frame helper (`neutralFrame(seq, yaw, pitch)` in `game/movement.ts`): axes 0, fire/reload/jump false.
- C4. `frameFor`: in duel, open, not paused, locked → real; unlocked → neutral; paused, closed or no duel → none.
- C2. `Latch` reused for Space: one jump frame per press (controls wiring: manual).
- F1. `cameraFeel` (60 Hz frames, dtMs 16.67): at rest on the ground → offsetY 0, roll 0, fovDelta 0; walking at full speed for 1 s → max |offsetY| ≤ 0.04 and both signs seen; strafing right at full speed → roll approaches −2° in radians (after 30 frames within 0.1°); the same after 72 frames at 144 Hz (frame-rate independent); full speed → fovDelta approaches +3°; landing from fall speed 6.5 with no horizontal speed (bob 0) → dip 0.052 then 0 after 150 ms; dip capped at 0.08.
- Manual: walking ramps up and slides to a stop; jump arc feels right; bob/dip/roll/FOV subtle; remote opponent's jumps look smooth; no rubber-banding at 60+ Hz.

## Edge cases

- Landing and jumping on the same tick: a jump frame on the landing tick is ignored if the landing happens at step (6) after (3); the next press works (on_ground true at the start of that tick).
- Paused duel: no steps; state frozen (velocity kept) and resumed as is.
- Rejoin: the server state is authoritative; the client's spawn reset is corrected by the first snapshot (incl. velocity).
- Non-finite frames: stepped as neutral (D6).
- `reconcile` only runs when the snapshot contains my body; otherwise prediction continues unchanged.
- `vel` and `on_ground` are on every `EntityState`; only players exist today.
- `CameraFeel` reads the latest tick's state while the position is drawn smoothed: intentional (feel needs velocity, not position).
- A new landing during a running dip restarts the dip from the new fall speed; jumping during a dip keeps the dip recovering on schedule.
- f32/f64 drift between server and client: reconciled every snapshot (ADR-0007).

## Affected files

- `shared/src/movement.rs` (state step + tests), `shared/src/protocol.rs` (`jump`, `vel`, `on_ground`); `client/src/game/movement.ts` (+ new test), `client/src/net/protocol.ts`.
- `server/src/game/duel/mod.rs`, `duel/components.rs` (body state), duel/match tests.
- `client/src/game/prediction.ts` (+ tests), `client/src/input/controls.ts` (Space latch), `client/src/game/cameraFeel.ts` (new) + test, `client/src/render/scene.ts` (`setView` offset/roll/FOV), `client/src/main.ts` (wiring).
- Docs: `docs/game-design.md` (Movement), `docs/architecture/README.md`, `CLAUDE.md` (mirror line mentions state).

## Implementation order

Each slice: tests first, all suites, clippy/fmt, `npm run build`, commit.

1. **Rust state step**: `MotionState`, new `step`, constants (`PLAYER_SPEED` renamed `MAX_SPEED`): M1–M10. Accepted temporary seam: today's stateless function survives as `step_position` (same instant-velocity formula, `MAX_SPEED`) until slice 3 removes it, so the server keeps building.
2. **TS mirror**: same cases in `movement.test.ts`; the TS stateless `step` survives as `stepPosition` (callers renamed) until slice 4, so the client keeps building.
3. **Protocol + server**: `jump`, `vel`, `on_ground`; duel bodies on `MotionState`; Rust wrapper removed; walking tests recomputed (e.g. `duel/tests.rs` queen walk: the 4-tick ramp costs 0.4 m, so the range and aim pitch are recomputed): P1, P2, G1–G4. Between slices 3 and 4 the client still predicts instant velocity against an accelerating server: a short-lived, accepted rubber-band.
4. **Client prediction, neutral frames, jump key**: `Predictor` on state, `dropPending`, reconcile from full state, neutral frames while unlocked (D11, `frameFor`), Space latch, TS `stepPosition` removed: C1–C4.
5. **Camera feel**: `cameraFeel.ts` + `setView` wiring: F1.
6. **Docs**.
