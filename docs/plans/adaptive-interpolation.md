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
| D1 | **Timeline** (Q1): each snapshot is placed at `tick × TICK_MS` (`TICK_MS = 1000 / TICK_RATE_HZ`). Each push records its arrival offset `at − tick × TICK_MS` in a window of the last 60 pushes (2 s at 30 Hz); `base` = the window's minimum offset (the least delayed arrival). Local time maps to the timeline as `serverMs(now) = now − base`. Interpolation brackets by tick: render tick `r = (now − base − delay) / TICK_MS`; `a` = the newest snapshot with `tick ≤ r`, `b` the next; `alpha = (r − a.tick) / (b.tick − a.tick)`, clamped 0..1; before the first snapshot → the first, after the newest → the newest (as today). |
| D2 | **Target delay** (Q2): `target = clamp(TICK_MS + p95 + 10, 50, 150)` ms, `p95` = the 95th percentile of `offset − base` over the window (sorted, index `floor(0.95 × (n − 1))`). Recomputed on every push. |
| D3 | **Smoothing** (Q3): `sample()` moves the delay in use toward the target by at most 1 ms per call (one call per rendered frame), then samples. |
| D4 | **Reset** (Q4): `clear()` and a push whose offset exceeds `base` by more than 500 ms (pause/resume, stall) empty the offset window (the reset push starts the new one) and set the delay in use to 100 ms (`INITIAL_DELAY_MS`); the snapshot buffer is kept (it is on ticks). `clear()` also empties the buffer, as today. |
| D5 | **Rewind cap** (Q5): `MAX_REWIND_TICKS` 6 → 9 (300 ms), `HISTORY_TICKS` 30 unchanged; ADR-0008's numbers ("200 ms", "~2× the 100 ms interpolation delay") and plan lag-compensation D2 are updated. |
| D6 | **Interface**: `Interpolator.push(entities, tick, at?)`, `sample(now?)`, `clear()` unchanged; new read-only `delayMs` (the delay in use) for tests. `INTERP_DELAY_MS` is replaced by `INITIAL_DELAY_MS = 100` and exported clamps `MIN_DELAY_MS = 50`, `MAX_DELAY_MS = 150`. GLOSSARY **Interpolation** gains "by an adaptive delay on the server's tick timeline". |

## Expected behaviours (tests)

`client/src/game/interpolation.test.ts` (pushes at `at = 1000 + tick × TICK_MS + lateness`, samples once per 16 ms
"frame"):
- I1 (Q7a): 120 steady pushes (lateness 0) and a sample after each → `delayMs` reaches `MIN_DELAY_MS` (50) and stays.
- I2 (Q7b): 300 pushes with lateness from a seeded sequence uniform in [0, 60] ms, a sample after each → after the
  last, `delayMs` is within ±5 ms of `TICK_MS + p95 + 10` (≈ 100) and inside the clamp.
- I3 (Q7c): with the I2 arrivals and an entity at `x = tick` (constant speed), samples every 16 ms after `delayMs`
  settles (delay constant) give `x` increasing by `16 / TICK_MS` ± 1e-6 per sample (linear in time; arrival jitter
  does not bend it).
- I4 (Q7d): in I1 and I2, consecutive `delayMs` values differ by ≤ 1 ms.
- I5 (Q7e): steady pushes to tick 60, then a 5 s gap, then steady pushes from tick 61 (`at` + 5000): the offset window
  resets (`delayMs` back to 100), and within 10 further pushes `sample().tick` is ≥ the pushed tick − 6 (drawing
  follows the new timeline, not frozen on the newest).
- I6 (Q7f): existing view-tick tests rewritten to the timeline: two snapshots ticks 10 and 13 pushed on time, sampled
  with the delay at `INITIAL_DELAY_MS` at `serverMs = 13 × TICK_MS + 50` → render tick 11.5 → `pos` halfway, `tick`
  11; after-newest → 13; before-first → 10; one snapshot → its tick; empty → `{ entities: [], tick: 0 }`.
- I7 (D4): `clear()` → `delayMs` 100 and an empty sample.

`server/src/game/duel/combat.rs`:
- R1 (Q7g): `rewind_is_capped_at_nine_ticks`: on the line at tick 31 only; fire at 40 reporting view tick 0 → clamps
  to 31: hit; view 40 (present) and view 32 miss.

## Edge cases

- Fewer than 2 offsets: `p95 = 0` → target = the 50 ms clamp floor once eased.
- Out-of-order or repeated ticks cannot arrive over one WebSocket (TCP order); a repeated tick is pushed as is.
- A server tick restart (new match) is preceded by `clear()` in `main.ts` (unchanged).
- The view tick sent with inputs is the floor of the render tick, as today, so lag compensation now sees ~50 ms
  smaller rewinds on clean connections.

## Affected files

`client/src/game/interpolation.ts`, `client/src/game/interpolation.test.ts`, `server/src/game/duel/combat.rs`,
`docs/adr/0008-…`, `docs/plans/lag-compensation.md` (D2 value), `GLOSSARY.md`, this plan.

## Slices

1. Timeline interpolation with the fixed initial delay (D1, D6): I6 rewritten red → green.
2. Adaptive target + smoothing + reset (D2–D4): I1, I2, I4, I5, I7 red → green; I3.
3. Rewind cap (D5): R1 red → green; docs.
