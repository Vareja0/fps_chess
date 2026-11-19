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
| D1 | **One helper** (Q6): a pure `shared::ticks_at(ms: u32, hz: u32) -> u32` (`const fn`, nearest tick: `(ms × hz + 500) / 1000`, not clamped: `ticks_at(0, _) == 0`) and `shared::ticks(ms) = ticks_at(ms, TICK_RATE_HZ)`; mirrors `ticksAt`/`ticks` in `client/src/net/protocol.ts` (which `movement.ts` already imports). Every tick-counted constant is written as `ticks(<ms>)`; `u8`/`u16` constants narrow with `as` behind a `const _: () = assert!(ticks(…) <= u8::MAX as u32);` (Rust). |
| D2 | **Durations**, chosen so every value at 30 Hz is exactly today's (30 Hz → 60 Hz): weapons interval / reload — pistol 400 ms (12 → 24) / 1500 (45 → 90), shotgun 900 (27 → 54) / 2500 (75 → 150), SMG 100 (3 → 6) / 2000 (60 → 120), rifle 133 (4 → 8) / 2200 (66 → 132), heavy 133 (4 → 8) / 3500 (105 → 210); traits `CHARGE_TICKS` 500 (15 → 30), `CHARGE_COOLDOWN` 5000 (150 → 300), `DASH_TICKS` 200 (6 → 12), `DASH_COOLDOWN` 3000 (90 → 180), `BLINK_COOLDOWN` 10 000 (300 → 600); `MAX_REWIND_TICKS` 300 (9 → 18), `HISTORY_TICKS` 1000 (30 → 60); `INPUT_BUDGET_CAP` 267 ms (8 → 16: the client's `MAX_FRAME_S` catch-up burst of up to 15 frames at 60 Hz, plus one — just enough, noted); `MAX_PENDING_INPUTS` 1067 (32 → 64); `EVENT_BUFFER` 2133 (64 → 128: the slow-client tolerance stays ≈ 2 s); interpolation `WINDOW` 2000 (60 → 120) and `MAX_BUFFER` 1067 (32 → 64). Server constants the tests use become `pub(crate)`. |
| D3 | **The rate** (Q7): `TICK_RATE_HZ = 60` in `shared/src/lib.rs` and `client/src/net/protocol.ts` (kept in step by hand; `welcome` reports it). One input frame and one snapshot per tick. Storage types fit (`active: u8` ≤ 30, `cooldown: u16` ≤ 600); wire unchanged. |
| D4 | **Rate-agnostic tests**: tests that count ticks for a duration derive counts from `ticks(ms)`/`TICK_RATE_HZ`/`TICK_DT` (e.g. pistol pulls on frames 1 and `1 + ticks(400)`; `DT = TICK_DT`; loops over `TICK_RATE_HZ` steps for one second); single-step numerics assert per-second outcomes. Slice 1 finds them with a grep checklist: `30`, `/ 30`, `/30`, `1000 / 30`, `33`, `16.7`, and the literal tick counts of D2 (12, 45, 27, 75, 3, 60, 4, 66, 105, 15, 150, 6, 90, 300, 9, 8, 32, 64) in tests and fixtures. Known sites: `shared/src/movement.rs` tests (`DT`, `0..30`), `client/src/game/movement.test.ts`, `fixedStep.test.ts`, `prediction.test.ts`, `interpolation.test.ts` (arrival counts as seconds), `server/src/game/duel/tests.rs` (budget, cooldown `[1, 91]`, `14.0/30`, `6.5/30`), `server/src/game/duel/combat.rs` tests (fire-rate pulls, reloads, rewind 31/9), `server/src/game/tests.rs` (`2/30`, magazine pulls, reload 45), `shared/src/protocol.rs` weapon JSON fixtures (derived from `WeaponView::of`). |
| D5 | **Docs**: ADR-0001 (the 30 Hz line, the "at most 8" budget line, a 60 Hz/`ticks` consequence); ADR-0008 ("9 ticks at 30 Hz" → "300 ms"); `docs/architecture/README.md` (30 Hz mentions); `docs/game-design.md` ("Ticks are 1/30 s", the weapon table in ms/rates); stale 30 Hz comments (`fixedStep.ts`, `weapons.rs`, `combat.rs`, `interpolation.ts`); `CLAUDE.md` mirror list gains `ticks_at`/`ticks` (Rust, `shared/src/lib.rs`) ↔ `ticksAt`/`ticks` (TS, `protocol.ts`). |

## Expected behaviours (tests)

- K1 (`shared` and TS): `ticks_at` at 30 and 60 Hz for the D2 table (e.g. 400 → 12 / 24, 133 → 4 / 8, 267 → 8 / 16,
  1067 → 32 / 64, 2133 → 64 / 128, 0 → 0); `ticks(1000) == TICK_RATE_HZ`.
- K2 (real time, independent of `ticks`): for every weapon and trait constant, `count / TICK_RATE_HZ` seconds is within
  half a tick of its spec duration (literal seconds in the test: pistol 0.4 s / 1.5 s, …, blink cooldown 10 s);
  rewind cap 0.3 s, history 1 s.
- K3 (match test, paused time): one second of a running duel produces `TICK_RATE_HZ` snapshots ± 1; at slice 2
  `welcome.tick_rate == 60` and `TICK_RATE_HZ == 60` on both sides (a TS test asserts the client constant).
- K4: the full suites are green at 30 Hz after slice 1b and unchanged at 60 Hz after slice 2 (except fixes for any
  missed 30 Hz assumption, each made rate-agnostic per D4).

## Edge cases

- Physics with dt halved (semi-implicit Euler) changes jump apex and stopping distances by a few percent; accepted
  (the feel tests assert ranges in time, D4).
- `STEP_UP` per move and snap-down are per step: with half-size steps, ramps and steps are climbed at least as well.
- The interpolation floor (50 ms) is now 3 ticks; unchanged on purpose (out of scope).
- Bandwidth: ≈ 7.3 KB/s down and ≈ 1.6 KB/s up per duelist (binary, ADR-0010); server work per duel doubles
  (snapshot per client per tick). Accepted.
- rAF jitter at 60 Hz alternates 0 and 2 ticks per frame: the input budget (cap 16) absorbs it; the ticker's
  `MissedTickBehavior::Skip` under load skips more ticks (prediction reconciles as today).

## Affected files

`shared/src/lib.rs`, `shared/src/weapons.rs`, `shared/src/movement.rs`, `client/src/net/protocol.ts`,
`client/src/game/movement.ts`, `client/src/game/interpolation.ts`, `server/src/game/duel/combat.rs`,
`server/src/game/duel/mod.rs`, `server/src/gateway/session.rs`, the tests that count ticks (server duel/combat/match,
shared movement, client movement/interpolation/weapon/prediction), `docs/adr/0001-…`, `docs/adr/0008-…`, `docs/architecture/README.md`, `docs/game-design.md`, `CLAUDE.md`, this plan.

## Slices

1a. `ticks_at`/`ticks` on both sides: K1 red → green.
1b. Every D2 constant through `ticks` (values unchanged at 30 Hz), K2 red → green, tests rewritten rate-agnostic per
    the D4 checklist; everything green at 30 Hz.
2. Flip `TICK_RATE_HZ` to 60 on both sides in one commit: K3 red → green; any missed 30 Hz assumption fixed per D4.
3. Docs (D5).
