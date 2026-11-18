# Plan: adaptive interpolation on the server tick timeline, and a 300 ms rewind cap

Issue: none (latency review item 3, after per-frame-fire and tcp-nodelay). Relies on: [GLOSSARY.md](../../GLOSSARY.md)
(**Interpolation**, **Snapshot**, **Tick**, **View tick**, **Rewind**, **Lag compensation**),
[ADR-0008](../adr/0008-lag-compensation-by-capped-position-rewind.md), plan [lag-compensation](lag-compensation.md).
Qn = the grilling questions (all answered "yes" to the recommendation).

## Goal

Draw remote duelists as little in the past as the connection allows (≈ 50 ms on a clean one, today a fixed 100 ms),
at an even speed despite uneven arrivals, and let lag compensation cover slower connections (cap 300 ms, today 200).

## Out of scope

HUD/debug display of the delay; protocol changes (`view_tick` still comes from `sample()`); own-player prediction and
smoothing; extrapolation past the newest snapshot (still clamped to it).

## Decisions

| # | Decision |
| --- | --- |
| D1 | **Timeline** (Q1): each snapshot is placed at `tick × TICK_MS` (`TICK_MS = 1000 / TICK_RATE_HZ`). Each push records its arrival offset `at − tick × TICK_MS` in a window of the last 60 pushes (2 s at 30 Hz); `base` = the window's minimum offset (the least delayed arrival). Rendering uses one slewed quantity, the **lag** (ms between local time and the drawn point of the timeline): render tick `r = (now − lag) / TICK_MS`; `a` = the newest snapshot with `tick ≤ r`, `b` the next; `alpha = (r − a.tick) / (b.tick − a.tick)`, clamped 0..1; before the first snapshot → the first, after the newest → the newest (as today). The delay is `lag − base`. |
| D2 | **Target** (Q2): `target delay = clamp(TICK_MS + p95 + 10, 50, 150)` ms, `p95` = the 95th percentile of `offset − base` over the window (sorted, index `floor(0.95 × (n − 1))`; 0 with fewer than 2 offsets); `target lag = base + target delay`. Recomputed on every push. |
| D3 | **Smoothing** (Q3, refined in review: per frame would tie the speed to the frame rate): the lag moves toward the target lag **by time**, at most `SLEW_MS_PER_S = 20` ms per second of `now` elapsed since the previous `sample()` (≤ 2 % change of drawn speed), with hysteresis: it starts moving when `|target lag − lag| > 5` ms and stops once within 0.5 ms. A change of `base` therefore never jumps the drawing; it is eased like a delay change. **Snap**: when `|target lag − lag| > SNAP_MS = 250` (far beyond normal jitter: a stall's catch-up burst, see edge cases), the lag is set to the target lag at once. **Time step**: `dt = now − previous sample's now`, clamped to [0, 100] ms; 0 on the first sample after construction, `clear()` or a reset (they forget the previous sample time); a `now` earlier than the previous one gives 0. |
| D4 | **Reset** (Q4): the first push after construction or `clear()`, and a push whose offset exceeds `base` (the window's minimum before this push) by more than 500 ms (pause/resume, stall), empty the offset window (that push starts the new one) and snap the lag to `offset + INITIAL_DELAY_MS` (100). The snapshot buffer is kept on a reset (it is on ticks); `clear()` also empties it, as today. A tick going backwards (new duel, rejoin) is always preceded by `clear()` (`main.ts` calls it on a new match and on duel/match transitions; unchanged). |
| D5 | **Rewind cap** (Q5): `MAX_REWIND_TICKS` 6 → 9 (300 ms), `HISTORY_TICKS` 30 unchanged. A shot's rewind ≈ one-way input latency + the delay (≤ 150 ms) + up to a tick; 300 ms covers ≈ 150 ms one-way at the maximum delay, more at the usual ≈ 50 ms. Cost (written into ADR-0008): a 50 % wider window in which a hit can land on a target that has since moved behind cover, and a lying client can claim older views. ADR-0008 (the 6-tick/200 ms figures, the "~2× the 100 ms interpolation delay" rationale, the tuning sentence), plan lag-compensation D2, the GLOSSARY **Rewind** entry ("capped at 200 ms"), the `combat.rs` doc comment and `docs/architecture/README.md` ("100 ms in the past") are updated. |
| D6 | **Interface**: `Interpolator.push(entities, tick, at?)`, `sample(now?)`, `clear()` unchanged; new getters `delayMs` (`lag − base`; 100 before any push) and `lagMs` (the lag) for tests. `INTERP_DELAY_MS` (used only in this module and a test comment) becomes `INITIAL_DELAY_MS = 100`; exported `MIN_DELAY_MS = 50`, `MAX_DELAY_MS = 150`, `SLEW_MS_PER_S = 20`, `SNAP_MS = 250`. GLOSSARY **Interpolation** gains "by an adaptive delay on the server's tick timeline". |

## Expected behaviours (tests)

`client/src/game/interpolation.test.ts`. **Driver**: a simulated clock; frames at `now = 1000 + k × 16` ms; snapshot n
(tick n) is due at `at_n = max(at_{n−1}, 1000 + n × TICK_MS + lateness_n)` (TCP keeps order); before each frame's
`sample(now)`, every snapshot with `at ≤ now` is pushed with that `at`.
- I1 (Q7a): lateness 0 for 6 s → `delayMs` is within 0.5 ms of 50 from 4 s after the first push on (target 50 since
  33.3 + 0 + 10 < 50; 100 → 50 at 20 ms/s takes 2.5 s).
- I2 (Q7b): lateness 0 for 3 s, then from a seeded generator (mulberry32, seed 7) uniform in [0, 60] ms for 10 s →
  from 8 s after the first push on, `delayMs` stays ≥ 70 (raised off the 50 it had settled at) and ≤ `MAX_DELAY_MS`.
- I3 (Q7c, a regression guard from slice 1 on): the I2 arrivals, an entity at `x = tick`: from 1 s after the first
  push on (across the 50 → ~100 transition), every frame's `x` advances by `16 / TICK_MS` within ±3 %, never moves
  backwards, and `sample().tick` never exceeds the newest pushed tick.
- I4 (Q7d): in I1 and I2, consecutive `lagMs` values differ by ≤ `SLEW_MS_PER_S × 16 / 1000` + 1e-9 ms (frames exactly
  16 ms apart; no snap occurs in them).
- I5 (Q7e, pause): lateness 0 to tick 60, then nothing for 5 s, then lateness 0 from tick 61 with `at` shifted by
  5000 (the ticker was paused): the push of tick 61 resets (`delayMs` = 100), and 1 s later `sample().tick` is ≥ the
  newest pushed tick − 6.
- I6 (Q7f): view-tick tests on the timeline, each assertion on a fresh `Interpolator` sampled once (no slewing): ticks
  10 and 13 pushed at `at = 1000 + tick × TICK_MS`; `sample(now)` with `now = 1000 + 11.5 × TICK_MS + 100` → `pos`
  halfway (`toBeCloseTo`), `tick` 11; `now` well after → 13; before the first → 10; one snapshot → its tick; empty →
  `{ entities: [], tick: 0 }`.
- I7 (D4): `clear()` after pushes → `delayMs` 100 and an empty sample.
- I8 (D3 snap, stall): lateness 0 to tick 60; then ticks 61..=210 all arrive at once at `at = 1000 + 210 × TICK_MS +
  5000` (a 5 s stall, then the backlog): within 3 frames after the burst `delayMs` ≤ `MAX_DELAY_MS`.
- I9 (D3 time step): a `sample(now)` with `now` earlier than the previous one, and one 10 s after it, change `lagMs`
  by at most `SLEW_MS_PER_S × 0.1` ms.

`server/src/game/duel/combat.rs`:
- R1 (Q7g): `rewind_is_capped_at_nine_ticks` (was `…_six_ticks`; tick 34 → 31, cap 6 → 9): on the line at tick 31
  only; fire at 40 reporting view tick 0 → clamps to 31: hit; view 40 (present) and view 32 miss.

## Edge cases

- A catch-up burst after a stall: its first push resets (if > 500 ms late, lag snapped to its offset + 100); later
  burst pushes lower `base` by up to the stall, so the target lag drops by > `SNAP_MS` and the lag snaps (I8). The
  drawing jumps forward once, to the present: accepted after a stall.
- Jitter above ≈ 100 ms p95: the delay clamps at 150 ms and the render tick may pass the newest snapshot; remote
  duelists then hold at the newest position (stutter). Accepted (as today, beyond 100 ms).
- A forward tick jump with continuous arrival gives a smaller offset and lowers `base` (eased).
- The view tick sent with inputs is the floor of the render tick, as today.

## Affected files

`client/src/game/interpolation.ts`, `client/src/game/interpolation.test.ts`, `server/src/game/duel/combat.rs`,
`docs/adr/0008-…` (header clamp text, consequences, an amendment note naming this plan), `docs/plans/lag-compensation.md`
(the 200 ms / `[0, 6]` figures), `GLOSSARY.md` (Interpolation, Rewind),
`docs/architecture/README.md`, this plan.

## Slices

1. Timeline interpolation with the initial delay (D1, D6, the reset-on-first-push part of D4): I6 rewritten red →
   green; I3 added as a regression guard.
2. Target + time-based slew + snap + time step (D2, D3): I1, I2, I4, I8, I9 red → green.
3. Reset on a late push and `clear()` (D4): I5, I7 red → green.
4. Rewind cap (D5): R1 red → green (also its comments); docs.
