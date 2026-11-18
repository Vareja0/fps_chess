# ADR-0007: Stateful shared movement step

Status: accepted (2026-11-15, #19)

Movement in duels gets momentum and a jump (acceleration, friction, gravity), so a duelist's movement is no
longer a pure function of position and input. We make it a deterministic state step,
`step(state, input, dt) -> state` with the motion state `{ pos, vel, on_ground }`, shared by the server (authority) and the
client (prediction), and put `vel` and `on_ground` on the wire next to `pos` so the client reconciles from the
server's full state and replays its unacknowledged inputs exactly.

## Considered options

- **Send only position and re-derive velocity on the client** (from the last two positions): no protocol change,
  but velocity from finite differences is wrong after a correction, a landing or a wall, so replays drift and the
  player rubber-bands.
- **Full state on the wire** (chosen): a few more bytes per entity per snapshot; reconciliation is exact.

## Consequences

- `shared/src/movement.rs` and its hand mirror `client/src/game/movement.ts` (ADR-0002) now carry state; every
  movement change (e.g. piece traits, #14) extends that state and both mirrors together.
- The server computes in `f32`, the client mirror in JS doubles. Predictions differ by tiny amounts; each snapshot
  reconciles from the server state, so differences never accumulate. Tests compare with tolerances, not equality.
- All movement constants live in the shared step (and its mirror), not in callers.
- The step takes the arena's boxes: `step(state, input, dt, boxes)` (plan arena D3), and gravity always applies,
  so walking off cover falls. The old ±30 clamp (`ARENA_HALF_SIZE`) is gone; the floor and the boxes bound the
  duelist. The body vs hitbox shape mismatch (an AABB body, a cylinder hitbox, both from `BODY_HALF` /
  `BODY_HEIGHT` in `shared/src/arena.rs`) is accepted.
- Piece traits (#14, plan [traits](../plans/traits.md)) extend both, as foreseen: the state gains the trait's
  `ability` (cooldown, running dash, air jump, key held, counted in input frames) and the step takes the duelist's
  trait, `step(state, input, dt, boxes, trait)`. Cooldowns are server state like positions, so the server enforces
  them and prediction replays them exactly.
- Ramps (#37, plan [ramps](../plans/ramps.md)) extend the step again: `step(state, input, dt, boxes, trait, ramps)`
  lifts a body up a ramp (at most `STEP_UP` per move), snaps a walking body down onto a ramp or the floor (so stepping off anything up to `STEP_UP` tall lands at once), and
  treats a ramp's high end and high sides as walls; the blink sweep follows ramp surfaces. Ramps are checked before
  boxes in each axis, so a body leaving a ramp's top is level with the platform it leads to.
