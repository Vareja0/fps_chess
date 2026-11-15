# Plan: smooth own movement in duels

Issue: #18. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Smoothing**, **Prediction**, **Interpolation**, **Tick**,
**Input frame**, **Snapshot**), [ADR-0001](../adr/0001-authoritative-rust-server-fixed-tick.md) (fixed 30 Hz tick),
[ADR-0002](../adr/0002-threejs-client-with-hand-mirrored-protocol.md).

## Goal

Walking in first person moves as smoothly as the display's frame rate. The client keeps predicting and reconciling on
whole 30 Hz ticks, but draws the own player between its last two predicted positions.

## Out of scope

- Server tick rate, protocol, remote-entity interpolation (unchanged).
- Easing in server corrections over several frames (Q2).
- Extrapolation (Q1).

## Decisions

| # | Decision |
| --- | --- |
| D1 | Smoothing as a blend between ticks (Q1a): the own player is drawn at `lerp(prev, pos, alpha)`, `alpha = min(acc / TICK_DT, 1)` (so in [0, 1]), where `acc` is the fixed-step accumulator (seconds) left after this frame's ticks. Adds at most one tick (≤ 33 ms) of movement delay; mouse look stays per-frame and immediate. |
| D2 | `Predictor` keeps `prev` (position at the start of the latest tick) next to `pos`. `apply(input)`: `prev = pos`, then step. `hold()`: `prev = pos` (a tick with no input). `reset(p)`: `prev = pos = p`. `reconcile(...)`: computes the corrected `pos` as today and shifts `prev` by the same correction (`prev += newPos − oldPos`), so the blend follows the corrected path and the correction itself snaps (Q2a). `drawn(alpha)` returns the blend as a fresh `Vec3` (alpha clamped to [0, 1]); `reset` copies its argument (no aliasing). |
| D3 | Every fixed tick of the client loop either applies an input (running duel, socket open) or calls `hold()` (every other tick: paused duel, closed socket, chess phase — harmless there), so a pause never freezes the view mid-blend (Q3). |
| D4 | The accumulator maths moves to a pure helper `client/src/game/fixedStep.ts`: `advance(acc: seconds, elapsedMs: ms) -> { ticks: count, acc: seconds, alpha }`: adds `elapsedMs / 1000` clamped to [0, 0.25], takes whole `TICK_DT`s off as `ticks`, `alpha = min(acc / TICK_DT, 1)`. `main.ts` stores the returned `acc` back, runs `ticks` ticks and draws with `alpha`. |
| D5 | Effects use the drawn position (Q4): a tick where the own weapon fires pushes `{ yaw, pitch }` (that input's) onto a local `fired` list; after the tick loop, if the list is not empty, one muzzle flash is shown and each entry draws a tracer from the gun spot of `predictor.drawn(alpha)` with its own yaw/pitch (several ticks in one frame share the drawn position); the list is then emptied. `frame` stores the frame's `alpha` in a module variable `lastAlpha` (initially 0); the snapshot handler, which runs between frames, ends a tracer of a remote shot that hit me at `predictor.drawn(lastAlpha)` (after a `reset` that is the new position, so no per-reset bookkeeping). |
| D6 | Camera: `scene.setView(predictor.drawn(alpha), yaw, pitch)` every frame in first person. |

## Expected behaviours (Vitest, pure modules)

`client/src/game/prediction.ts`:

- S1. After `reset([0,0,0])` and one `apply` of a forward input (yaw 0, 1 tick = 8/30 m): `drawn(0)` = [0,0,0], `drawn(1)` = `pos` = [0,0,−8/30], `drawn(0.5)` = [0,0,−4/30].
- S2. `alpha` outside [0, 1] is clamped: `drawn(−1)` = `prev`, `drawn(2)` = `pos`.
- S3. `hold()` after an `apply`: `drawn(0)` = `drawn(1)` = `pos`.
- S4. `reset(p)` after movement: `drawn(0)` = `drawn(1)` = `p`.
- S5. Reconcile with a correction (start at the origin, well inside the arena bound): apply 2 forward inputs (seq 1, 2), then `reconcile(serverPos = pos after seq 1 + [1, 0, 0], ack 1)` → `pos` and `prev` both moved by +1 on x; `drawn(0.5)` is the midpoint of the shifted pair. Reconcile with no correction (server agrees) leaves `drawn` unchanged. With every input acked (`ack 2`, empty replay), `prev` shifts by `serverPos − oldPos`.
- S7. `reconcile` right after `reset([0,0,0])`, no inputs: `serverPos [2,0,0]` → `drawn(0)` = `drawn(1)` = [2,0,0].
- S8. `drawn` returns a new array each call (mutating it does not move the predictor), and `reset` does not keep the caller's array.
- S6. Existing behaviour kept: replaying unacked inputs after reconcile gives the same `pos` as today.

`client/src/game/fixedStep.ts`:

- F1. `advance(0, 50)` at 30 Hz → 1 tick, `acc` ≈ 0.01667 s, `alpha` ≈ 0.5.
- F2. `advance(0, 10)` → 0 ticks, `alpha` = 0.3.
- F3. `advance(0, 1000)` → elapsed capped at 250 ms → 7 ticks, `alpha` ≈ 0.5.
- F4. `alpha` is always in [0, 1]; `acc` returned is always < `TICK_DT`.
- F5. `advance(0.01, −5)` (clock went back) → 0 ticks, `acc` 0.01.

Manual:

- C1. Duel on a 60+ Hz display: holding W or strafing glides smoothly; mouse look unchanged.
- C2. Pause (opponent leaves) and resume: the view does not jump or drift.
- C3. Tracers start at the gun spot of the drawn camera position.

## Edge cases

- Duel start / rejoin: `reset(spawn)` → no slide from the previous position.
- Leaving first person: `reset(pos)` as today (`leaveFirstPerson`), so `prev = pos`.
- A frame running several ticks (slow frame): `prev` is the start of the last tick only; the blend covers just that tick (correct).
- `acc` near `TICK_DT` due to float error: `alpha` clamped to at most 1 (D4).
- A snapshot reconciles right after `reset` (no `apply` yet): `prev` shifts with `pos` (S7).

## Affected files

- `client/src/game/prediction.ts` (+ new `prediction.test.ts`), `client/src/game/fixedStep.ts` (new) + test,
  `client/src/main.ts` (loop, camera, effects).
- Docs: `docs/architecture/README.md` "Local prediction" row mentions smoothing.

## Implementation order

1. **Predictor smoothing**: `prev`, `hold`, `drawn`, reconcile shift: S1–S8.
2. **Fixed-step helper**: `fixedStep.ts`: F1–F4.
3a. **Loop and camera**: `main.ts` uses `advance`, `hold` (same loop as `dropReload`), camera at `drawn(alpha)` (C1, C2).
3b. **Effects**: fired queue and `lastAlpha` for tracers (C3); architecture doc.
