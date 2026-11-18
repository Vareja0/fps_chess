# Plan: the server fires per input frame

Issue: none (found while reviewing latency, after #33). Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Input frame**, **Pull**, **Shot**,
**Input budget**, **Tick**, **View tick**, **Rewind**, **Lag compensation**), [ADR-0007](../adr/0007-stateful-shared-movement-step.md),
[ADR-0008](../adr/0008-lag-compensation-by-capped-position-rewind.md), plans [weapons](weapons.md),
[lag-compensation](lag-compensation.md), [input-budget](input-budget.md).
Qn = the grilling questions (all answered "yes" to the recommendation).

## Problem

`Duel::tick` hands combat only the **last** applied frame of each duelist (`Combat::aim`), and that frame's trigger
stays held on later ticks with no frame. The client's `WeaponModel.step` (`client/src/game/weapon.ts`) runs once per
frame. So when a tick applies several frames (catch-up bursts), a `fire` on any frame but the last is lost on the
server while the client predicted and drew it; a shot is aimed with the tick's last yaw/pitch, not the firing
frame's; and its origin is the shooter's end-of-tick position.

## Goal

Every applied input frame steps the shooter's weapon on the server exactly as `WeaponModel.step` does on the client, and
a shot uses its own frame's aim, view tick and shooter position.

## Out of scope

Client changes (the client already steps per frame), TCP_NODELAY, interpolation delay, tick rate, protocol changes.

## Decisions

| # | Decision |
| --- | --- |
| D1 | **Per-frame weapon** (Q1): each duelist gets a weapon clock (`clock: u64`, frames stepped). For every applied frame, in order: `clock += 1`; a reload due at `clock` completes (magazine full); the frame's `reload` starts one if none runs and the magazine is not full; then, if `fire` and not reloading and ammo > 0 and `clock >= ready_at`: one pull (`ready_at = clock + interval_ticks`, ammo − 1, an empty magazine starts a reload at `clock + reload_ticks`). This is `WeaponModel.step` line for line; the server weapon step and `weapon.ts` become a hand-mirrored pair (CLAUDE.md rule list). `ready_at` starts at 1 as today. Interval and reload counts stay in the existing `interval_ticks` / `reload_ticks` fields (one frame = one tick at the honest rate). |
| D2 | **No frame, no fire** (Q2): nothing persists between ticks: no held trigger, no pending reload request. `Combat::aim`, `Combat::release`, `Trigger`, `reload_requested` and the duel-tick weapon clock (`duel_tick`) are removed; `Duel::back` no longer calls `release`. |
| D3 | **Several pulls per tick** (Q3): a tick may resolve several pulls of one shooter; each is checked against the target rewound to its own frame's `view_tick` (capped as today), spread rolled per pull in order (attacker's frames first, then the defender's). All damage of the tick is summed and applied together after every pull, as today. |
| D4 | **Positions** (Q4): the shot's origin is the shooter's eye at its feet **after that frame's movement step**. The target's history stays one end-of-tick entry per tick, pushed before any pull resolves (unchanged). |
| D5 | **Interface**: `Combat::tick(match_tick, pos: [[f32; 3]; 2], frames: [&[Fired]; 2], boxes, ramps) -> DuelStep`, where `pos` are the end-of-tick feet (history) and `pub struct Fired { yaw, pitch, fire, reload, view_tick, feet: [f32; 3] }` is one applied frame as combat sees it (`feet` = shooter feet after the frame's step). `apply_inputs` returns a `Vec<Fired>` (one per applied frame, in order; a non-finite frame gives a neutral one: fire false, reload false, its current yaw, pitch 0, view tick 0, so it still advances the clock like on the client). Per pull, the origin (eye), `hit_distance`'s `from` and the falloff distance all use that pull's `Fired.feet`; the target comes from its history at `match_tick − min(match_tick − view_tick, 6)` (`rewound` takes the pull's view tick instead of the stored trigger's). |
| D6 | **Docs**: ADR-0008's sentence "the shot starts at the shooter's present eye" is amended to "the shooter's eye after the firing frame's movement step", plus one line that every frame steps the weapon. CLAUDE.md's mirror list gains the weapon step in `combat.rs` ↔ `WeaponModel.step` in `weapon.ts`; both header comments point at this plan. Glossary gains **Pull** (done with the plan). |
| D7 | **Accepted consequences**: a starved client's weapon clock stalls (no reload progress, `ammo`/`reloading` in snapshots freeze) until frames arrive, as on the client. Frames the server drops (stale seq, full queue) step the client's weapon but not the server's; snapshots' `ammo`/`reloading` (`Weapon.sync`) correct it, as today — out of scope. The spread RNG is consumed per pull in frame order; seeded tests with one pull per tick see the same rolls as before. |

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
- C6 (D3): Pawn (pistol, interval 12, spread 0.25° — the rewind tests' weapon at 40 m) vs Pawn, seed 7. Ticks 1..=11 run with no frames and the target at `BLACK` on tick 7 only,
  `[3, 0, 20]` on every other tick; tick 12 (target `[3, 0, 20]`) gets the attacker's 13 frames `[fire view 7, 11 × idle,
  fire view 10]`, all aimed at `BLACK`'s chest from `WHITE`, feet `WHITE`. Clock 1 fires (rewind 5 → tick 7, on the line:
  hit), clock 13 fires (rewind 2 → tick 10, off: miss). 2 shots, first hit, second miss.
- Existing combat tests adapted to send their held frame on every tick (a test helper), with unchanged expected
  numbers (fire-rate pulls 1, 5, 9…, reload at 130, reload requests, elimination at tick 21, same-tick kills). The
  `release` test and the "held trigger keeps firing" half of `nobody_fires_before…` are replaced by C4.
- A reload request on the first of 3 frames in one tick still counts (existing `a_reload_request_is_used_once`,
  now three frames in one tick).

`server/src/game/duel/tests.rs` (through `Duel`):
- C7: 8 frames queued on a fresh duel (budget cap 8, all apply on tick 1), `fire` on frame 3 only, every frame aimed
  at the other spawn's chest (the `frame` helper's pitch; `view_tick` 0 clamps to the only history entry): a shot from White on tick 1 (today none: the last applied frame does not fire), origin White's eye `[0, EYE_HEIGHT, -20]`. The input-budget
  B7 test (`a_fire_frame_over_the_budget_fires_on_a_later_tick`) stays; its comment "the tick's trigger is its last
  applied frame" becomes "frame 9 is applied, and fires, on tick 2".

`server/src/game/tests.rs` (match): tests that send one fire frame and expect later shots (found by running the suite
after slice 1's API change; candidates: the `trigger(…, true)` callers) send a held fire frame per tick instead, via
a helper; expected counts unchanged.

## Edge cases

- A shooter with zero frames in a tick: no weapon step, no reload progress (the client does the same while it sends
  nothing); the history still records its position.
- The duel ends on the tick's summed damage, as today; later frames in the same tick still resolve (as today with
  both duelists).
- Non-finite frames: neutral `Fired` (D5); never a shot.
- Rejoin/takeover (`back`): the weapon clock, `ready_at`, ammo and a running reload persist; only the queue is
  cleared (nothing else is pending any more). `back` must not reset the clock.
- A seat whose entity has no `Transform`: `apply_inputs` returns no frames.
- Damage past 0 health is clamped (`saturating_sub`); both dead on one tick still goes to the defender.
- Fire rate under a flood is bounded by the input budget (plan input-budget), not by the weapon.

## Affected files

`server/src/game/duel/combat.rs`, `server/src/game/duel/mod.rs`, `server/src/game/duel/tests.rs`,
`server/src/game/tests.rs`, `shared/src/weapons.rs` (doc comments: interval/reload counted in input frames, one per tick at the honest rate),
`client/src/game/weapon.ts` (header comment), `docs/game-design.md` (if it ties fire rate to server ticks),
`docs/adr/0008-…`, `CLAUDE.md`, this plan.

## Slices

1. **API change, behaviour kept for one frame per tick**: `Fired`, the new `Combat::tick`, the per-frame clock
   (D1, D2, D4, D5), `apply_inputs` returns the frames; existing combat/duel/match tests moved to "one held frame per
   tick" helpers with unchanged expected numbers; `aim`, `release`, `Trigger`, `duel_tick` removed (the `release`
   test and the held-trigger half of `nobody_fires_before…` dropped, covered by C4 next). Green.
2. **Per-frame behaviour tests**: slice 1 already loops over frames, so C1–C7 are verified by a mutation check
   instead of red-first: temporarily make combat use only each shooter's last frame and confirm C1, C2, C3, C5, C6
   and C7 fail; revert → green.
3. **Docs** (D6).
