# Plan: lag compensation by capped position rewind

Issue: #11. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Lag compensation**, **View tick**, **Rewind**, **Snapshot**, **Tick**),
[ADR-0002](../adr/0002-threejs-client-with-hand-mirrored-protocol.md), [ADR-0008](../adr/0008-lag-compensation-by-capped-position-rewind.md),
plans [arena](arena.md), [weapons](weapons.md).

## Goal

Hits match what the shooter saw: the server keeps a short per-duelist position history and checks each shot against
the target rewound to the shooter's reported view tick (the shooter stays in the present), capped at 200 ms (300 ms since plan [adaptive-interpolation](adaptive-interpolation.md)). A client with 100 ms ping no longer
has to lead targets.

## Out of scope

Client-side hit prediction beyond cosmetic effects; clock synchronisation beyond the interpolated view tick;
anti-cheat beyond the rewind cap (ADR-0008); rewinding cover (static); any change to damage, magazines or duel end.

## Decisions

| # | Decision |
| --- | --- |
| D1 | **Rewind scope** (Q1): only the target rewinds to the shooter's view tick — the ray starts at the shooter's **present** eye (where its predicted camera is) and the hitbox is the target's rewound body, the geometry the shooter saw (corrected after play-testing: rewinding the shooter too made every shot fired while moving start up to 1.6 m behind the camera — the client predicts its own position in the present, it never sees itself in the past). Cover and the floor are static: no rewind. |
| D2 | **Numbers** (Q2, _tuning_): `MAX_REWIND_TICKS = 6` (200 ms at 30 Hz; 9 / 300 ms since plan adaptive-interpolation D5) and `HISTORY_TICKS = 30` (1 s, headroom for tuning the cap). Every rewind request clamps into `[0, 6]`; the shot is never rejected, just rewound less. |
| D3 | **Wire** (Q3): `InputFrame` gains `view_tick: u64` — the `Snapshot.tick` the client's interpolated view showed when the frame was sampled. `#[serde(default)]` (old clients send nothing ⇒ 0). Clamp rule on the server: `rewind = processing_tick.saturating_sub(view_tick)`, then clamped to `[0, MAX_REWIND_TICKS]` (a future `view_tick` saturates to 0 — the present); a view tick older than the history falls back to the oldest stored position. `InputFrame::neutral` sends 0. The TS mirror carries `view_tick: number` (`neutralFrame` sets 0; the send path overrides it, plan slice 3). |
| D4 | **Client view tick** (Q4): the interpolator stores the server tick with each buffered snapshot; the rendered view sits between two snapshots' ticks, so the client sends `floor(a.tick + α·(b.tick − a.tick))` (α from the existing arrival-time lerp). One snapshot buffered ⇒ that snapshot's tick; none ⇒ 0. |
| D5 | **History home** (Q5): inside `Combat` (`server/src/game/duel/combat.rs`), which owns every hit rule. `Match::on_tick` increments its `tick` (the one `Snapshot.tick` carries) and passes it to `Duel::tick` → `Combat::tick`, which first pushes `(tick, pos)` per duelist into a 30-deep ring and **then** resolves each trigger pull against the clamped view (push-before-resolve: `view_tick == match_tick` must find the just-pushed present position). A pull's pellets share one rewind; two pulls in one tick rewind independently. Damage falloff uses the distance from the present eye to the rewound target's eye. `ShotEvent.origin` is the shooter's present eye (D1). |

## Expected behaviours (test cases)

Wire (`shared/src/protocol.rs`, mirror in `client/src/net/protocol.ts`; the guard test `clients_cannot_report_hits`
gains the field):

- W1. An input JSON without `view_tick` parses with `view_tick == 0`; with `"view_tick": 41` it parses as 41.
- W2. `InputFrame::neutral(seq, yaw, pitch)` carries `view_tick: 0`.

Server rewind (`server/src/game/duel/combat.rs`; `Combat::tick` gains a `match_tick: u64` first parameter):

- R1. **Rewind hit**: duelists 40 m apart; ticks 1–10 run with the target strafing off the aim line from tick 8; at tick 10 the attacker fires with `view_tick = 7` → hit (checked against the tick-7 position); the same shot with `view_tick = 10` → miss.
- R2. **Cap**: at match tick 40 the attacker fires with `view_tick = 0`; the target is on the aim line at tick 34 and **off it at every other tick** (in particular at tick 11, the oldest stored entry, and at ticks 35–40). → hit, and the hit proves the rewind landed exactly on tick 34: no rewind (40: off), cap 5 (35: off) or no cap at all (40 − 0 = 40, older than the history → falls back to tick 11: off) all miss.
- R3. **Future view tick**: `view_tick = match_tick + 5` → rewind 0 (present position used); must not panic on u64 subtraction.
- R4. **Early duel**: `view_tick` older than any history entry → the oldest stored position is used (no panic, no present-fallback).
- R5. **Uncompensated path**: `view_tick = match_tick` behaves exactly as today (rewind 0).
- R6. Non-finite positions/directions still never hit (existing tests, now through the rewound path).

Plumbing:

- G1. `Duel::tick` receives the post-increment `self.tick` from `Match::on_tick` (the value `Snapshot.tick` carries) and passes it through to `Combat::tick`.
- G2. Existing duel, weapon and movement tests keep passing through the new signature (fixtures updated, behavior unchanged where `view_tick` is the present tick). One fixture needs care: `shots_are_reported_by_net_id_and_a_kill_ends_the_duel` (server/src/game/duel/tests.rs) walks the queen 130 ticks and fires with a pitch computed for the present distance — its frame helper must set `view_tick` to the processing tick (seq == tick there), i.e. rewind 0 and today's geometry; otherwise the shot is checked against tick-(processing−cap) positions that the pitch and falloff don't assume.

Client (`client/src/game/interpolation.ts`, node-tested):

- V1. `push(entities, tick, at?)` stores the tick; `sample(now)` returns `{ entities, tick }`: between two arrivals `tick == floor(a.tick + α·(b.tick − a.tick))`; at or after the newest arrival `b.tick`; earlier than the first buffered arrival `buf[0].tick` (the existing `a = b` choice); one snapshot: that snapshot's tick; none: `0`.
- V2. The input the client sends carries the sampled view tick (wired in `main.ts`; type-level in slice 1, value in slice 3).

Manual:

- A duel under simulated latency (browser devtools throttling, ~100–200 ms) registers hits on the crosshair without leading; a replay of the same duel without throttling behaves as before.

## Edge cases

- One trigger pull (shotgun: all pellets) shares one rewind; the two duelists' pulls in the same tick rewind independently.
- Paused/away duels run no ticks: the history is untouched and no shots are processed.
- Rejoin releases the trigger and clears pending inputs; the history persists (positions froze while away).
- A modified client always sending `view_tick = now − 6` gets exactly the cap — allowed by design (ADR-0008).
- Garbage (`0`, huge, future) clamps via `saturating_sub` + range clamp; nothing is rejected, no error message.
- `view_tick` from a previous duel is harmless: clamping and history are per-duel (Combat is rebuilt each duel).

## Affected files

- `shared/src/protocol.rs` (`InputFrame.view_tick`, `neutral`, guard test), `client/src/net/protocol.ts` (mirror),
  `client/src/game/movement.ts` (`neutralFrame` mirror) and its tests `client/src/game/movement.test.ts`,
  `client/src/game/prediction.test.ts` (InputFrame literals / `neutralFrame` equality).
- `server/src/game/duel/combat.rs` (`Trigger.view_tick`, position history, rewind resolution, `tick` signature),
  `server/src/game/duel/mod.rs` (`Duel::tick(match_tick)`), `server/src/game/mod.rs` (`on_tick` passes the post-increment `self.tick`),
  `server/src/game/duel/tests.rs` + `server/src/game/tests.rs` fixtures.
- `client/src/game/interpolation.ts` (per-snapshot tick, sample returns the view tick), `client/src/game/interpolation.test.ts` (new),
  `client/src/input/controls.ts` (`sample` constructs `view_tick: 0`), `client/src/main.ts` (push with `msg.tick`, send the sampled tick).
- Docs: `GLOSSARY.md` and [ADR-0008](../adr/0008-lag-compensation-by-capped-position-rewind.md) (done with this plan);
  `CLAUDE.md` mirror line needs no new pair (`protocol.rs ↔ protocol.ts` already listed; the interpolator is client-only).

## Implementation order

Each slice: tests first, all suites, clippy/fmt, `npm run build`, commit.

1. **Wire**: `view_tick` on `InputFrame` (Rust + TS mirror together, ADR-0002): field, serde default, `neutral`/`neutralFrame`,
   guard test, W1–W2 (and the TS type), movement/prediction fixture updates, and `controls.ts` (`sample` constructs
   `view_tick: 0`, overridden by the send path in slice 3).
2. **Server rewind**: `Combat` history + rewind + clamp (R1–R6), `Duel::tick`/`Match::on_tick` plumbing (G1–G2);
   fixtures updated.
3. **Client**: interpolator stores snapshot ticks and returns the view tick (V1), `main.ts` sends it (V2; manual check).
   `sample` moves ahead of the fixed-step input loop in `main.ts` and is reused for `scene.sync`, so the inputs a
   frame sends carry that frame's view tick (a stall can emit several inputs per frame; they share it).
