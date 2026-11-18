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
| D1 | **Token bucket** (Q1): each seat has an input budget `budget: u8`. At the start of each `Duel::tick`, before applying, every seat's budget becomes `(budget + 1).min(INPUT_BUDGET_CAP)`, `INPUT_BUDGET_CAP = 8` (covers the client's longest catch-up burst: `MAX_FRAME_S` 0.25 s = 7.5 ticks, so up to 8 frames in one burst). The tick then applies at most `budget` queued frames in order and subtracts the number applied. Long-run: ≤ 30 frames/s + 8 banked at each duel start and each `back`. The cap's doc comment names its tie to the client's `MAX_FRAME_S` and `TICK_DT` (revisit the cap if either changes). |
| D2 | **Carry over** (Q2): accepted: an honest client that bursts repeatedly or whose clock runs fast builds a backlog of at most 32 frames (≈ 1 s of input lag), then frames drop; client handling is out of scope. frames over the budget stay in the queue for later ticks; the ack moves only to the last frame actually applied, so reconciliation stays exact (ADR-0007). Queue cap stays `MAX_PENDING_INPUTS = 32`; `input` still drops new frames when it is full (and when stale or paused). Non-finite frames count against the budget like any frame (they are stepped as neutral). Accepted: a carried-over frame's `fire`, `reload` and `view_tick` take effect on the tick that applies it (later), as with any late frame. |
| D3 | **Reset** (Q3): the seat constructor in `Duel::start` sets `budget = INPUT_BUDGET_CAP`; `back` sets the returning seat's budget to `INPUT_BUDGET_CAP` (next to its queue clear and ack reset), the other seat's is untouched. `back` also serves a takeover of a present seat; it refills that seat too (it already resets the queue and ack; one 8-frame bank per takeover is no meaningful gain). `away` does not change any budget. A full budget stays 8 after the tick's capped increment, so the first tick after start or `back` applies up to 8 queued frames. |
| D4 | **Scope** (Q4): server only (`server/src/game/duel/mod.rs`). Glossary **Input budget**; one consequence line in ADR-0001. No new ADR. |

## Expected behaviours (tests, `server/src/game/duel/tests.rs`)

- B1 (replaces `at_most_32_inputs_wait_for_a_tick` and its "ack 32 after tick 1"): on a fresh duel from `start()` (full budget), 40 non-moving frames, seqs 1..=40, are
  queued before any tick; `input()` drops 33..=40 (queue cap) at once. Ack is 8 after tick 1, n + 7 after tick n, 32
  after tick 25, and still 32 after tick 26.
- B2 (Q5a): duelist A queues 4 forward frames (`move_z` 1) per tick for 30 ticks; duelist B (a separate duel) queues
  1 forward frame per tick for 37 ticks. A's z after its 30 ticks ≤ B's z after its 37 ticks + 1e-4 and ≥ B's z after its 30 ticks − 1e-4 (A applies at
  most 8 + 29 = 37 steps (the budget supplies at most that; in practice 4 + 4 + 2 + 27); without the budget it
  applies 120. Frames dropped by the queue cap don't matter, all A's frames are identical).
- B3 (Q5b): a queen queues 4 frames per tick for 120 ticks, `ability` = true for all 4 frames on odd ticks and
  false on even ticks (so whichever frames survive the queue cap, a press edge exists whenever an odd-tick frame
  follows an even-tick one). Count dash starts as ticks where the cooldown after the tick is greater than before it.
  Expected 1 ≤ starts ≤ 2 (the lower bound stays 1: which frames survive the cap decides the second start): the budget allows ≤ 8 + 119 = 127 applied steps and a dash needs 90 steps of cooldown, so
  at most 2 (steps 1 and ≥ 91). Without the budget all 480 frames apply and edges come every 8 steps, giving ≥ 5. The
  honest 1-frame test `the_server_enforces_trait_cooldowns…` stays unchanged and green.
- B4 (Q5c): after spending the budget and 3 empty ticks, the next tick applies 4 (each empty tick banks one); and
  after 10 ticks with no input (budget full), 8 frames queued at once are all applied in the next tick
  (ack += 8); a 9th queued with them is applied the tick after.
- B5 (Q5d): after the budget is spent (8 frames applied on tick 1 from a 12-frame queue), ticks 2..=5 apply one
  each, ack 9, 10, 11, 12.
- B6 (Q5e): both seats spend their budgets (8 frames each, all applied on tick 1, before `away` clears the queues), White goes away and comes back (`away`,
  `back`): 8 frames queued by White after `back` are all applied in the next tick (ack 8), while 2 frames queued by
  Black that tick apply only 1 (Black's ack 8 → 9).
- B7 (D2): frames 1..=8 with `fire` false and frame 9 with `fire` true and `view_tick` 2 (struct update on `frame(…)`), queued on a fresh duel is not fired on tick 1 and is fired on tick 2 (`combat.aim` sees only the tick's last applied frame, so no shot on tick 1;
  a shot with `shooter` 1 on tick 2; all frames aimed at Black's chest, `move_z` 0).
- B8 (D3, code review): a takeover (`back` on a present seat) after spending the budget applies 8 the next tick.
- B9 (D2, code review): 9 non-finite frames on a fresh duel: tick 1 applies (acks) 8.
- Existing tests that queue one frame per tick stay green unchanged. `the_server_holds_each_weapon_to_its_fire_rate`
  (match tests) queued 120 frames in 12 ticks and waited for each batch's ack; it now reads one snapshot per batch of
  10 for 12 ticks (one pistol shot) and checks the frames arrived.

## Edge cases

- Empty queue: the budget still grows to the cap (an honest client's jitter tick banks one frame for the next).
- A paused duel does not tick, so the budget does not grow while paused.
- `apply_inputs` with no `Transform`: queue cleared as now (budget irrelevant).

## Affected files

`server/src/game/duel/mod.rs` (`Seat.budget`, `INPUT_BUDGET_CAP`, `apply_inputs` takes a frame limit),
`server/src/game/duel/tests.rs`. Already done with the plan: **Input budget** in `GLOSSARY.md`, the ADR-0001 line.

## Slices

1. B1, B2, B3, B4, B5, B7 red → budget + carry over (D1, D2) and the full budget at `start` → green.
2. B6 red → refill on `back` (D3) → green.
