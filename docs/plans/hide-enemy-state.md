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
- H1: White plays a queen (dash, heavy weapon: 60 rounds), Black a pawn (pistol: 8 rounds). Tick 1 applies one White
  frame that presses Shift and fires. In `visible_to(White, …)` White's own entity has `cooldown = DASH_COOLDOWN`,
  `active = DASH_TICKS − 1` and ammo 59, and Black's entity has a default ability, ammo 0 and `reloading` false
  (its real ammo is 8). In `visible_to(Black, …)` Black's own entity has ammo 8, and White's entity has a default
  ability, ammo 0 and `reloading` false.
- H2: positions, velocities, yaw, health and names are identical in both views.

`server/src/game/tests.rs` (match, through the sessions):
- H3: in a match duel (White pawn takes Black pawn), White sends a Shift frame (the pawn's charge): the snapshot that
  acknowledges it shows White its own `cooldown = CHARGE_COOLDOWN`; Black's snapshot of the same tick shows White's
  entity with cooldown 0 and ammo 0.

## Notes (plan review)

- The enemy's `ammo`/`reloading`/`ability` are meaningless on the wire; a future feature that needs them (e.g. an
  enemy reload indicator) must come through an explicit event.
- `vel` stays, so a running dash or charge is still visible as speed (as on screen): the redaction hides when a trait
  is ready, not that one is running.

## Edge cases

- A spectator does not exist; both seats get their own view. An away seat gets no snapshots (unchanged).
- The JSON fallback (binary-wire D4) carries the same redacted entities.

## Affected files

`server/src/game/duel/mod.rs`, `server/src/game/duel/tests.rs`, `server/src/game/mod.rs`, `server/src/game/tests.rs`,
`docs/plans/traits.md`, this plan.

## Slices

1. H1, H2 red → `Duel::visible_to` → green.
2. H3 red → fan-out uses it → green; docs.
