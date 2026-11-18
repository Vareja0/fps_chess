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
| D1 | **Token bucket** (Q1): each seat has an input budget `budget: u8`. At the start of each `Duel::tick`, before applying, every seat's budget becomes `min(budget + 1, INPUT_BUDGET_CAP)`, `INPUT_BUDGET_CAP = 8` (covers the client's longest catch-up burst: `MAX_FRAME_S` 0.25 s ≈ 7 frames). The tick then applies at most `budget` queued frames in order and subtracts the number applied. Long-run: ≤ 30 frames/s + a one-off 8. |
| D2 | **Carry over** (Q2): frames over the budget stay in the queue for later ticks; the ack moves only to the last frame actually applied, so reconciliation stays exact (ADR-0007). Queue cap stays `MAX_PENDING_INPUTS = 32`; `input` still drops new frames when it is full (and when stale or paused). Non-finite frames count against the budget like any frame (they are stepped as neutral). |
| D3 | **Reset** (Q3): the budget is `INPUT_BUDGET_CAP` when a duel starts and when a seat comes back (`back`, next to the queue clear and ack reset). `away` does not change it. Since the increment happens at the start of a tick and is capped, a full budget at start means the first tick applies up to 8. |
| D4 | **Scope** (Q4): server only (`server/src/game/duel/mod.rs`). Glossary **Input budget**; one consequence line in ADR-0001. No new ADR. |

## Expected behaviours (tests, `server/src/game/duel/tests.rs`)

- B1 (replaces `at_most_32_inputs_wait_for_a_tick`): 40 frames queued before the first tick (33..=40 dropped by the
  queue cap) → ack 8 after tick 1, then +1 per tick: ack 9 after tick 2, and 32 after tick 25; it stays 32 after tick 26.
- B2 (Q5a): a duelist sending 4 forward frames per tick for 30 ticks has ack 37 after tick 30 (tick 1 applies 8,
  ticks 2..=30 one each) and has moved less than 1.5× the z distance of a duelist sending 1 frame per tick for 30 ticks.
- B3 (Q5b): a queen sending 4 frames per tick with `ability` toggled on alternate frames for 120 ticks starts dashes
  (cooldown reset to `DASH_COOLDOWN` observed) at most twice — the same count as the honest 1-frame-per-tick test
  (`the_server_enforces_trait_cooldowns…`, which stays unchanged and green).
- B4 (Q5c): after 10 ticks with no input (budget full), 8 frames queued at once are all applied in the next tick
  (ack += 8); a 9th queued with them is applied the tick after.
- B5 (Q5d): after the budget is spent (8 frames applied on tick 1 from a 12-frame queue), ticks 2..=5 apply one
  each, ack 9, 10, 11, 12.
- B6 (Q5e): a seat that spends its budget, goes away and comes back (`away`, `back`) has a full budget again: 8
  frames queued after `back` are all applied in the next tick.
- Existing tests that queue one frame per tick stay green unchanged.

## Edge cases

- Empty queue: the budget still grows to the cap (an honest client's jitter tick banks one frame for the next).
- A paused duel does not tick, so the budget does not grow while paused.
- `apply_inputs` with no `Transform`: queue cleared as now (budget irrelevant).

## Affected files

`server/src/game/duel/mod.rs` (`Seat.budget`, `INPUT_BUDGET_CAP`, `apply_inputs` takes a frame limit),
`server/src/game/duel/tests.rs`, `GLOSSARY.md`, `docs/adr/0001-…`, this plan.

## Slices

1. Budget + carry over (D1, D2): B1, B4, B5, then B2, B3.
2. Reset on `back` (D3): B6.
