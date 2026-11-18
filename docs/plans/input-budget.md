# Plan: an input budget per duelist

Issue: #33. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Input frame**, **Ack**, **Tick**, **Input budget**,
**Motion state**), [ADR-0001](../adr/0001-authoritative-rust-server-fixed-tick.md),
[ADR-0007](../adr/0007-stateful-shared-movement-step.md), plan [movement-feel](movement-feel.md) D11.
Qn = the grilling questions of #33 (all answered "yes" to the recommendation).

## Goal

A duelist cannot move or recharge its trait faster than the server tick rate allows, whatever its client sends.
Today `apply_inputs` applies every queued frame each tick, and movement and trait timers advance per frame.

## Out of scope

Client changes, protocol changes, counting cooldowns in ticks, other abuse (#34, #35).

## Decisions

| # | Decision |
| --- | --- |
| D1 | **Token bucket** (Q1): each seat has an input budget `budget: u8`. At the start of each `Duel::tick`, before applying, every seat's budget becomes `(budget + 1).min(INPUT_BUDGET_CAP)`, `INPUT_BUDGET_CAP = 8` (covers the client's longest catch-up burst: `MAX_FRAME_S` 0.25 s ≈ 7 frames). The tick then applies at most `budget` queued frames in order and subtracts the number applied. Long-run: ≤ 30 frames/s + a one-off 8. The cap's doc comment names its tie to the client's `MAX_FRAME_S` and `TICK_DT` (revisit the cap if either changes). |
| D2 | **Carry over** (Q2): frames over the budget stay in the queue for later ticks; the ack moves only to the last frame actually applied, so reconciliation stays exact (ADR-0007). Queue cap stays `MAX_PENDING_INPUTS = 32`; `input` still drops new frames when it is full (and when stale or paused). Non-finite frames count against the budget like any frame (they are stepped as neutral). Accepted: a carried-over frame's `fire`, `reload` and `view_tick` take effect on the tick that applies it (later), as with any late frame. |
| D3 | **Reset** (Q3): the seat constructor in `Duel::start` sets `budget = INPUT_BUDGET_CAP`; `back` sets the returning seat's budget to `INPUT_BUDGET_CAP` (next to its queue clear and ack reset), the other seat's is untouched. `away` does not change any budget. A full budget stays 8 after the tick's capped increment, so the first tick after start or `back` applies up to 8 queued frames. |
| D4 | **Scope** (Q4): server only (`server/src/game/duel/mod.rs`). Glossary **Input budget**; one consequence line in ADR-0001. No new ADR. |

## Expected behaviours (tests, `server/src/game/duel/tests.rs`)

- B1 (replaces `at_most_32_inputs_wait_for_a_tick`): on a fresh duel from `start()` (full budget), 40 frames are
  queued before any tick; `input()` drops 33..=40 (queue cap) at once. Ack is 8 after tick 1, n + 7 after tick n, 32
  after tick 25, and still 32 after tick 26.
- B2 (Q5a): duelist A queues 4 forward frames (`move_z` 1) per tick for 30 ticks; duelist B (a separate duel) queues
  1 forward frame per tick for 37 ticks. A's z after its 30 ticks ≤ B's z after its 37 ticks + 1e-4 (A applies at
  most 8 + 29 = 37 steps; without the budget it applies 120).
- B3 (Q5b): a queen queuing 4 frames per tick, `ability` on for odd seqs, for 120 ticks: count dash starts as ticks
  where the cooldown after the tick is greater than before it. Exactly 2 (≤ 127 steps applied, dashes on applied steps
  1 and 91; without the budget, 480 steps give 6). The honest 1-frame test `the_server_enforces_trait_cooldowns…`
  stays unchanged and green.
- B4 (Q5c): after 10 ticks with no input (budget full), 8 frames queued at once are all applied in the next tick
  (ack += 8); a 9th queued with them is applied the tick after.
- B5 (Q5d): after the budget is spent (8 frames applied on tick 1 from a 12-frame queue), ticks 2..=5 apply one
  each, ack 9, 10, 11, 12.
- B6 (Q5e): both seats spend their budgets (8 frames each on tick 1), White goes away and comes back (`away`,
  `back`): 8 frames queued by White after `back` are all applied in the next tick (ack 8), while 2 frames queued by
  Black that tick apply only 1 (Black's ack + 1).
- B7 (D2): a `fire` frame queued 9th on a fresh duel is not fired on tick 1 and is fired on tick 2 (a shot event
  from White on tick 2, none on tick 1; White's weapon ready, aimed at Black's chest).
- Existing tests that queue one frame per tick stay green unchanged.

## Edge cases

- Empty queue: the budget still grows to the cap (an honest client's jitter tick banks one frame for the next).
- A paused duel does not tick, so the budget does not grow while paused.
- `apply_inputs` with no `Transform`: queue cleared as now (budget irrelevant).

## Affected files

`server/src/game/duel/mod.rs` (`Seat.budget`, `INPUT_BUDGET_CAP`, `apply_inputs` takes a frame limit),
`server/src/game/duel/tests.rs`. Already done with the plan: **Input budget** in `GLOSSARY.md`, the ADR-0001 line.

## Slices

1. Tests B1–B7 written first (red: B1, B2, B3, B4's 9th frame, B5, B6, B7 fail today), then budget + carry over +
   reset (D1–D3) → green.
