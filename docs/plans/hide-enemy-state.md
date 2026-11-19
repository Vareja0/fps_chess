# Plan: snapshots hide the enemy's trait and magazine state

Issue: #34. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Snapshot**, **Motion state**, **Duelist**, **Trait**),
[ADR-0007](../adr/0007-stateful-shared-movement-step.md), plans [traits](traits.md) D2, [binary-wire](binary-wire.md).
Qn = the grilling questions of #34 (all answered "yes").

## Goal

A client learns nothing about its enemy that the game does not show: no trait cooldown, running dash, air jump or key
state, no ammo count or reload state. Its own entity stays complete (exact reconciliation, ADR-0007).

## Out of scope

Protocol or codec changes (the fields stay, with default values); the enemy's position, velocity, ground state, yaw,
health and name (shown or derivable from positions); shots (already public events).

## Decisions

| # | Decision |
| --- | --- |
| D1 | **Redact per recipient** (Q1, Q2): in the snapshot sent to side S, the other duelist's entity has `ability = AbilityState::default()`, `ammo = 0`, `reloading = false`; every other field unchanged. S's own entity is unchanged. No protocol or wire change. |
| D2 | **Where** (Q3): `Duel::visible_to(side, entities: &[EntityState]) -> Vec<EntityState>` applies D1, next to `Duel::view(side)`; the match fan-out (`server/src/game/mod.rs`) sends each side `duel.visible_to(side, &entities)` instead of the shared clone. (Refined from Q3's "Tick carries both views": a function keeps `Tick::Snapshot` and its many test users unchanged; the rule still lives in the duel module.) |
| D3 | **Docs** (Q5): plan traits D2 gains a line pointing here. |

## Expected behaviours (tests)

`server/src/game/duel/tests.rs`:
- H1: a queen (White) dashes and fires once (pistol? no — the queen has the heavy weapon) at tick 1; in
  `visible_to(White, …)` White's entity has the dash cooldown, its active dash and ammo 59; Black's entity (the
  defender, untouched) has default ability, ammo 0, reloading false while its real ammo is 8. In
  `visible_to(Black, …)` White's entity has default ability, ammo 0, reloading false, and Black's own ammo is 8.
- H2: positions, velocities, yaw, health and names are identical in both views.

`server/src/game/tests.rs` (match, through the sessions):
- H3: after White's queen-less pawn presses Shift (charge) in a duel, White's snapshot shows its own charge cooldown
  and Black's snapshot shows White's entity with cooldown 0 and ammo 0.

## Edge cases

- A spectator does not exist; both seats get their own view. An away seat gets no snapshots (unchanged).
- The JSON fallback (binary-wire D4) carries the same redacted entities.

## Affected files

`server/src/game/duel/mod.rs`, `server/src/game/duel/tests.rs`, `server/src/game/mod.rs`, `server/src/game/tests.rs`,
`docs/plans/traits.md`, this plan.

## Slices

1. H1, H2 red → `Duel::visible_to` → green.
2. H3 red → fan-out uses it → green; docs.
