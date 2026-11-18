# Plan: the server fires per input frame

Issue: none (found while reviewing latency, after #33). Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Input frame**,
**Input budget**, **Tick**, **View tick**, **Rewind**, **Lag compensation**), [ADR-0007](../adr/0007-stateful-shared-movement-step.md),
[ADR-0008](../adr/0008-lag-compensation-by-capped-position-rewind.md), plans [weapons](weapons.md),
[lag-compensation](lag-compensation.md), [input-budget](input-budget.md).
Qn = the grilling questions (all answered "yes" to the recommendation).

## Problem

`Duel::tick` hands combat only the **last** applied frame of each duelist (`Combat::aim`), and that frame's trigger
stays held on later ticks with no frame. The client's `Weapon.step` (`client/src/game/weapon.ts`) runs once per
frame. So when a tick applies several frames (catch-up bursts), a `fire` on any frame but the last is lost on the
server while the client predicted and drew it; a shot is aimed with the tick's last yaw/pitch, not the firing
frame's; and its origin is the shooter's end-of-tick position.

## Goal

Every applied input frame steps the shooter's weapon on the server exactly as `Weapon.step` does on the client, and
a shot uses its own frame's aim, view tick and shooter position.

## Out of scope

Client changes (the client already steps per frame), TCP_NODELAY, interpolation delay, tick rate, protocol changes.

## Decisions

| # | Decision |
| --- | --- |
| D1 | **Per-frame weapon** (Q1): each duelist gets a weapon clock (`clock: u64`, frames stepped). For every applied frame, in order: `clock += 1`; a reload due at `clock` completes (magazine full); the frame's `reload` starts one if none runs and the magazine is not full; then, if `fire` and not reloading and ammo > 0 and `clock >= ready_at`: one pull (`ready_at = clock + interval_ticks`, ammo − 1, an empty magazine starts a reload at `clock + reload_ticks`). This is `Weapon.step` line for line; the server weapon step and `weapon.ts` become a hand-mirrored pair (CLAUDE.md rule list). `ready_at` starts at 1 as today. Interval and reload counts stay in the existing `interval_ticks` / `reload_ticks` fields (one frame = one tick at the honest rate). |
| D2 | **No frame, no fire** (Q2): nothing persists between ticks: no held trigger, no pending reload request. `Combat::aim`, `Combat::release`, `Trigger`, `reload_requested` and the duel-tick weapon clock (`duel_tick`) are removed; `Duel::back` no longer calls `release`. |
| D3 | **Several pulls per tick** (Q3): a tick may resolve several pulls of one shooter; each is checked against the target rewound to its own frame's `view_tick` (capped as today), spread rolled per pull in order (attacker's frames first, then the defender's). All damage of the tick is summed and applied together after every pull, as today. |
| D4 | **Positions** (Q4): the shot's origin is the shooter's eye at its feet **after that frame's movement step**. The target's history stays one end-of-tick entry per tick, pushed before any pull resolves (unchanged). |
| D5 | **Interface**: `Combat::tick(match_tick, pos: [[f32; 3]; 2], frames: [&[Fired]; 2], boxes, ramps) -> DuelStep`, where `pos` are the end-of-tick feet (history) and `pub struct Fired { yaw, pitch, fire, reload, view_tick, feet: [f32; 3] }` is one applied frame as combat sees it (`feet` = shooter feet after the frame's step). `apply_inputs` returns a `Vec<Fired>` (one per applied frame, in order; a non-finite frame gives a neutral one: fire false, reload false, its current yaw, pitch 0, view tick 0, so it still advances the clock like on the client). |
| D6 | **Docs**: ADR-0008 consequences gain one line (origin = shooter after the firing frame's step; every frame steps the weapon). CLAUDE.md's mirror list gains the weapon step ↔ `weapon.ts`. No glossary change (**Input frame**, **View tick** cover it). |

## Expected behaviours (tests)

`server/src/game/duel/combat.rs` (unit, through `Combat::tick`):
- C1 (Q5a): one tick with the attacker's frames `[fire, no fire]` (aimed at the chest) resolves 1 shot (today 0).
- C2 (Q5b): frames `[aim A + fire, aim B]` in one tick: the shot's `dir` is along aim A (pistol, spread < 0.3°: the
  angle to aim A < 0.5° and to aim B > 5°).
- C3 (Q5c): frames with `feet` F1 (fires) then F2 in one tick, end-of-tick `pos` F2: the shot's origin is the eye
  over F1.
- C4 (Q5d): a tick with a fire frame then a tick with no frames: 1 shot, then none.
- C5 (Q5e): pistol (interval 12): 13 held fire frames in one tick fire on frames 1 and 13 → 2 shots in that tick;
  the same 13 frames one per tick fire on ticks 1 and 13.
- C6 (D3): two pulls in one tick, view ticks 7 and 10, target on the aim line at tick 7 only: first hits, second misses.
- Existing combat tests adapted to send their held frame on every tick (a test helper), with unchanged expected
  numbers (fire-rate pulls 1, 5, 9…, reload at 130, reload requests, elimination at tick 21, same-tick kills). The
  `release` test and the "held trigger keeps firing" half of `nobody_fires_before…` are replaced by C4.
- A reload request on the first of 3 frames in one tick still counts (existing `a_reload_request_is_used_once`,
  now three frames in one tick).

`server/src/game/duel/tests.rs` (through `Duel`):
- C7: 9 frames on a fresh duel, the attacker fires on frame 3 only (frames 1..=8 apply on tick 1): a shot on tick 1
  (today none, since the last applied frame does not fire); replaces B7 of plan input-budget only in that B7 stays
  true (frame 9 firing alone shows on tick 2).

`server/src/game/tests.rs` (match): tests that send one fire frame and expect later shots send held frames each tick
instead; expected counts unchanged.

## Edge cases

- A shooter with zero frames in a tick: no weapon step, no reload progress (the client does the same while it sends
  nothing); the history still records its position.
- The duel ends on the tick's summed damage, as today; later frames in the same tick still resolve (as today with
  both duelists).
- Non-finite frames: neutral `Fired` (D5); never a shot.

## Affected files

`server/src/game/duel/combat.rs`, `server/src/game/duel/mod.rs`, `server/src/game/duel/tests.rs`,
`server/src/game/tests.rs`, `docs/adr/0008-…`, `CLAUDE.md`, this plan.

## Slices

1. C1–C6 red → `Combat::tick` takes `frames` with the per-frame clock (D1–D5), `Duel::tick` passes them, existing
   combat/duel/match tests adapted → green.
2. C7 (duel level) → green (should pass after slice 1; confirm red on `main` first).
3. Docs (D6).
