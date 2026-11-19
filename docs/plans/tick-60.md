# Plan: a 60 Hz tick, durations in time units

Issue: none (latency review item 4, after binary-wire). Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Tick**, **Input
frame**, **Input budget**, **Rewind**, **Interpolation delay**), [ADR-0001](../adr/0001-authoritative-rust-server-fixed-tick.md),
[ADR-0007](../adr/0007-stateful-shared-movement-step.md), [ADR-0010](../adr/0010-binary-hot-path.md).
Qn = the grilling questions of items 4+5 (all answered "yes").

## Goal

Halve the tick's share of latency (input waits ≤ 16.7 ms for the next tick instead of ≤ 33.3 ms; snapshots twice as
often) by running the server and the client prediction at 60 Hz, with every gameplay duration unchanged in real time.

## Out of scope

Retuning any duration (weapon rates, trait timings, rewind cap, interpolation clamps stay as they are in ms); physics
constants (already per second); the protocol (binary snapshots already, ADR-0010); the 50 ms interpolation floor.

## Decisions

| # | Decision |
| --- | --- |
| D1 | **One helper** (Q6): `shared::ticks(ms: u32) -> u32` (`const fn`, rounds to the nearest tick: `(ms × TICK_RATE_HZ + 500) / 1000`) and its mirror `ticks(ms)` in `client/src/net/protocol.ts`. Every tick-counted constant is written as `ticks(<ms>)` (narrowed with a const assertion where the type is `u8`/`u16`). |
| D2 | **Durations** (unchanged in real time; values at 30 Hz → 60 Hz): weapons (`shared/src/weapons.rs`) interval / reload — pistol 400 ms (12 → 24) / 1500 ms (45 → 90), shotgun 900 (27 → 54) / 2500 (75 → 150), SMG 100 (3 → 6) / 2000 (60 → 120), rifle 133 (4 → 8) / 2200 (66 → 132), heavy 133 (4 → 8) / 3500 (105 → 210); traits (`movement.rs` ↔ `movement.ts`) `CHARGE_TICKS` 500 ms (15 → 30), `CHARGE_COOLDOWN` 5000 (150 → 300), `DASH_TICKS` 200 (6 → 12), `DASH_COOLDOWN` 3000 (90 → 180), `BLINK_COOLDOWN` 10 000 (300 → 600); `MAX_REWIND_TICKS` 300 ms (9 → 18), `HISTORY_TICKS` 1000 (30 → 60); `INPUT_BUDGET_CAP` = `ticks(250) + 1` (8 → 16; the client's `MAX_FRAME_S` burst plus one); `MAX_PENDING_INPUTS` = `ticks(1000)` (32 → 60); `EVENT_BUFFER` = `ticks(1000) + 4` (64 → 64 at 60 Hz; was ≈ 2 s at 30); the interpolation `WINDOW` = 2 s of ticks (60 → 120). |
| D3 | **The rate** (Q7): `TICK_RATE_HZ = 60` in `shared/src/lib.rs` and `client/src/net/protocol.ts` (kept in step by hand, as today; the `welcome` message reports it). The client sends one input frame per tick (60/s), the server one snapshot per tick. Storage types still fit: `active: u8` ≤ 30, `cooldown: u16` ≤ 600, wire fields unchanged. |
| D4 | **Tests are rate-agnostic** where they count ticks for a duration: expected counts come from `ticks(ms)` / `TICK_RATE_HZ` (e.g. a pistol pulls on frames `1` and `1 + ticks(400)`), so the same test holds at 30 and 60 Hz. Tests about one step's physics (e.g. "speed builds up over N ticks") assert the per-second outcome instead (reaches top speed within its time). |
| D5 | **Docs**: ADR-0001 gains a line (30 → 60 Hz, durations in time units via `ticks`); the GLOSSARY **Tick** entry needs no change (it names `TICK_RATE_HZ`); `CLAUDE.md` mirror list gains `ticks` ↔ `ticks`. |

## Expected behaviours (tests)

- K1 (`shared`): `ticks(400) == 24`, `ticks(133) == 8`, `ticks(250) == 15`, `ticks(0) == 0` at 60 Hz (written as
  `ticks(1000) == TICK_RATE_HZ` and the rounding cases); TS mirror test with the same values.
- K2: every D2 constant equals its ms value through `ticks` (one table test each side), so a future rate change keeps
  real-time durations.
- K3 (match test, paused time): one second of a running duel produces `TICK_RATE_HZ` (60) snapshots ± 1, and
  `welcome.tick_rate` is 60.
- K4: the existing suites pass after D4's rewrite at 30 Hz (slice 1) and unchanged at 60 Hz (slice 2), except
  assertions about single-step numerics, which are rewritten per D4.

## Edge cases

- Physics with dt halved (semi-implicit Euler) changes jump apex and stopping distances by a few percent; accepted
  (the feel tests assert ranges in time, D4).
- `STEP_UP` per move and snap-down are per step: with half-size steps, ramps and steps are climbed at least as well.
- The interpolation floor (50 ms) is now 3 ticks; unchanged on purpose (out of scope).
- Bandwidth: ≈ 7.3 KB/s down and ≈ 1.6 KB/s up per duelist (binary, ADR-0010).

## Affected files

`shared/src/lib.rs`, `shared/src/weapons.rs`, `shared/src/movement.rs`, `client/src/net/protocol.ts`,
`client/src/game/movement.ts`, `client/src/game/interpolation.ts`, `server/src/game/duel/combat.rs`,
`server/src/game/duel/mod.rs`, `server/src/gateway/session.rs`, the tests that count ticks (server duel/combat/match,
shared movement, client movement/interpolation/weapon/prediction), `docs/adr/0001-…`, `CLAUDE.md`, this plan.

## Slices

1. `ticks` on both sides (K1 red → green), every constant written through it at 30 Hz (K2 red → green: values
   unchanged at 30 Hz), tests rewritten rate-agnostic (D4) — all green at 30 Hz.
2. Flip `TICK_RATE_HZ` to 60 on both sides: K3 red → green; any test still tied to 30 Hz fixed per D4.
3. Docs (D5).
