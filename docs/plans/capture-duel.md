# Plan: capture starts a 1v1 duel and its result decides the square

Issue: #7. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Duel**, **Duelist**, **Attacker**, **Defender**, **Health**,
**Time limit**, **Grace period**, **Rejoin**, **Arena**, **Failed capture**, **Exposed king**, **King capture**, **Result**),
[docs/game-design.md](../game-design.md) ("Capture → duel", "Disconnects"),
[ADR-0001](../adr/0001-authoritative-rust-server-fixed-tick.md), [ADR-0002](../adr/0002-threejs-client-with-hand-mirrored-protocol.md)
(hand mirror), [ADR-0004](../adr/0004-captures-resolved-by-fps-duel.md), [ADR-0006](../adr/0006-rejoin-by-per-match-token.md) (rejoin token),
[match-phases plan](match-phases.md) (D-numbers below prefixed `MP-` refer to it), `server/src/rules` (`ChessGame`, `DuelWinner`).

## Goal

Replace the 5 s stand-in duel with a real one: both duelists fight in first person with a placeholder hitscan gun,
start at full health, and the duel ends at 0 health or after the 60 s time limit. The outcome is applied to the
board through `ChessGame::play(mv, Some(winner))`. A duelist who disconnects pauses the duel for their grace period
and may rejoin with a per-match token; if they do not, they lose the duel and, since the chess phase has no grace
until #15, then forfeit the match (intentional, decided in Q5; game-design.md "Disconnects" notes it).

## Out of scope

- Weapon tiers, per-piece guns, fire modes, spread, ammo (#8). One placeholder gun for every piece.
- Real arena, walls, cover, collision (#9). Placeholder arena: open floor, square bound.
- Client duel view polish: shot effects, hit markers, enemy health bars, sounds (#10).
- Lag compensation (#11): hits are tested against the target's current server position.
- Movement traits (#14).
- Rejoin outside a duel, the 60 s total-disconnect forfeit, chess-phase grace (#15). Chess-phase disconnect stays an immediate forfeit (MP-D1).

## Decisions

| # | Decision |
| --- | --- |
| D1 | Placeholder gun (Q1): hitscan ray from the eye (`pos + (0, EYE_HEIGHT, 0)`, `EYE_HEIGHT = 1.7`) along the input's yaw/pitch, against the opponent's vertical cylinder hitbox (radius `0.4`, from `pos.y` to `pos.y + 1.8`). Infinite range, no obstruction (no walls). `DUEL_HEALTH = 100`, `SHOT_DAMAGE = 20`. Same gun for every piece. |
| D2 | Aim direction: `(-sin(yaw)·cos(pitch), sin(pitch), -cos(yaw)·cos(pitch))` (yaw 0 looks down -Z as in `movement.rs`; positive pitch looks up, as the client's `Controls`). |
| D3 | Shooting is evaluated **once per server tick** (Q9): first every duelist's queued inputs are applied (movement), then each duelist whose **latest applied input frame** has `fire = true` and whose gun is ready shoots at the other's post-movement position. The gun is ready on the first tick and then `FIRE_COOLDOWN_TICKS = 8` ticks after each shot (a shot at tick n, next possible at n + 8). Holding fire from the duel's first tick shoots at duel ticks 1, 9, 17, 25, 33. A duelist with no applied frame yet in this duel is not firing; the latest frame persists across ticks with no new input (trigger held). |
| D4 | All shots in one tick resolve simultaneously (Q6): damage from both is applied after both shots are decided. Health saturates at 0. |
| D5 | Duel end, checked after damage each tick: one duelist at 0 → the other wins, reason `eliminated`; **both** at 0 → defender wins, `eliminated`. No snapshot is sent for the deciding tick (Q10). |
| D6 | Time limit: **60 s** of running (unpaused) duel time. On expiry: more health wins; equal health → defender. Reason `timeout`. Exact instant via a `sleep_until(ends_at)` branch, resolved first on every wake (as MP-D21 / MP-D24). Nothing is decided at 59.999 s. |
| D7 | Both duelists start every duel at `DUEL_HEALTH`; cooldowns and latest frames reset per duel. |
| D8 | Outcome on the board via `ChessGame::play(mv, Some(DuelWinner::Attacker / Defender))` (already implements normal capture, failed capture, king lost its duel → `king_lost_duel`, exposed king). Then as after any move (MP-D27): game over → final `MatchState` then `MatchEnded`; otherwise the side to move's clock starts and a `MatchState` (chess phase) is broadcast. |
| D9 | King capture (`MoveKind::KingCapture`) never starts a duel: `play(mv, None)`, game ends `king_capture` (already wired; now reachable). Every other capture duels, including en passant (defender = the pawn taken). A pawn's promoting capture duels as a pawn and promotes only on an attacker win (rules engine). |
| D10 | `ServerMessage::DuelEnded { winner: DuelRole, reason: DuelEndReason, attacker_health, defender_health }` (Q7), `DuelRole = attacker | defender`, `DuelEndReason = eliminated | timeout | abandoned`. Sent (`try_send`; failures ignored, the next state broadcast handles them per MP-D25) to every seat present, **before** the post-duel `MatchState`. |
| D11 | Placeholder arena (Q2): wire id `"placeholder"`; open floor, spawns unchanged (white `(0,0,-20)` yaw π, black `(0,0,20)` yaw 0, MP-D11). `ARENA_HALF_SIZE = 30.0`: `shared::movement::step` clamps x and z to `[-30, 30]` (mirrored in `client/src/game/movement.ts`, ADR-0002). |
| D12 | `PhaseView::Duel` gains `arena: String`, `time_left_ms: u64` (floored, at send), `waiting_for: Option<Color>` (the away side, null when running), `grace_ms: Option<u64>` (that side's remaining grace, floored, at send; null when running). `EntityKind::Player` gains `health: u32`. `shared::DUEL_HEALTH = 100` (mirrored in TS). |
| D13 | **Away**: during a duel, a seat becomes away on `Leave` from its session or when a send finds its channel `Closed` (snapshot send `is_closed()`, or a `MatchState` `try_send` → `Closed`). `Full` keeps MP-D17 (forfeit). In the chess phase, `Leave` / `Closed` stay an immediate forfeit (MP-D1). |
| D14 | **Pause** (Q4): while any seat is away the duel is paused: the time limit's remaining time is frozen, no ticks run (ticker dropped), no snapshots, inputs are dropped (pending cleared, `Input` commands ignored for every seat). Each pause change (a seat goes away, a seat rejoins) broadcasts `MatchState` to the seats present. On resume the ticker restarts (its immediate first tick sends a snapshot right after the resume `MatchState`), `ends_at = now + remaining`. Tick counter keeps counting (MP-D26). Health, positions and cooldowns are kept. |
| D15 | **Grace budget** (Q14): each duelist has 15 s of grace per duel. Going away at `t` sets that seat's deadline `t + grace_left`; rejoining at `t'` subtracts `t' − t` from `grace_left`. |
| D16 | **Grace expiry** (Q5): when an away seat's deadline passes (exact, `sleep_until` on the earliest away deadline, a `select!` branch after commands; checked first on every wake in `before()`): if the other seat is also away → match stops quietly (nothing sent; the other's remaining grace is moot because after the duel it would be absent in the chess phase, which forfeits; a later rejoin gets `rejoin_rejected` since the task is gone). Otherwise that duelist loses the duel, reason `abandoned`: `DuelEnded` to the present seat, the outcome applied (D8); if the game did not end on the board, the still-away seat then forfeits: `MatchEnded { winner: present side, reason: opponent_left }`. So the present player sees `DuelEnded`, `MatchState`, `MatchEnded`. |
| D17 | **Rejoin token** (Q3, ADR-0006): the matchmaker gives each seat a random UUID v4 `rejoin_token`; `MatchStarted` gains `rejoin_token` (only the recipient's). The matchmaker keeps `token → MatchHandle` (`Mutex<HashMap>`; entries whose handle `is_closed()` are pruned when looked up and when a match is created). `Matchmaker::rejoin_handle(&token) -> Option<MatchHandle>` returns only open handles. |
| D18 | **Rejoin** (Q3, Q15): client message `{"type":"rejoin","token"}`, accepted by the session only while Idle (otherwise `error "already joined"`, like `join`). Session looks up the handle; none, or sending to it fails → `rejoin_rejected` and stay Idle. Otherwise it sends `MatchCommand::Rejoin { token, session_id, tx }` (fresh channel) and waits (state `Rejoining`). |
| D19 | Match accepts a `Rejoin` iff the token is one of its seats' and the phase is a duel (seat away **or present**: a present seat is taken over, Q15). Accept: the old session (if present) gets `SessionEvent::Replaced` on its old channel; the seat takes the new `session_id` and `tx`; `ack_input_seq = 0`, pending cleared, latest frame cleared (not firing); grace budget charged only for time actually away. Then to the new channel: `Assigned(handle, side)`, `MatchStarted` (same `match_id`, `side`, `opponent_name`, same `rejoin_token`); then if nobody is away the duel resumes; `MatchState` to every present seat. Reject (unknown token for this match, or chess phase): `RejoinRejected` to the given `tx`; nothing to anyone else. |
| D20 | Session on `SessionEvent::Replaced` → goes Idle without sending `Leave`, tells its client `error "rejoined elsewhere"`. Session in `Rejoining`: `Assigned` → InMatch; `ToClient(msg)` → forwarded (`RejoinRejected` → Idle); channel closed with no `Assigned` → `rejoin_rejected`, Idle; socket closes → nothing sent (the match notices the closed channel, D13). |
| D21 | Neither the match nor the registry keeps the command channel open: the match stores a `WeakMatchHandle` (wrapping `mpsc::WeakSender`) to build `Assigned` on rejoin, and the registry stores `WeakMatchHandle`s too; `rejoin_handle` upgrades (none if the task is gone). So `rx.recv() → None → Flow::End(None)` keeps working. |
| D26 | Seats are keyed by side: `Match.clients` becomes a two-entry map `Color → Client`, `Client` gains `session_id: String`; commands find their seat by scanning for the session id. Rejoin swaps `session_id`/`tx` in place; a stale session id is unknown. `components::Player.session_id` (unused) is removed. |
| D27 | Old session after takeover: `Replaced` is sent with `try_send`; if lost (old channel full), the old session's channel later closes (`None`) while `handle.is_closed()` is false → session treats that as replaced too (`error "rejoined elsewhere"`, Idle, no `match_vanished`). `match_vanished` stays for `None` with a closed handle. |
| D28 | One helper decides a delivery failure: `seat_failed(side, Closed|Full)`: in a duel, `Closed` → away (D13); otherwise (chess phase, or `Full`) → `remove` (forfeit). Used by `broadcast_state`, `reject`, snapshot sends, `DuelEnded` sends ignore failures (D10). Start-of-match `announce` keeps today's rules. |
| D29 | Duel timing state: `MatchPhase::Duel` holds `ends_at: Option<Instant>` (running) and `time_left: Duration` (frozen while paused); `before()` checks the time limit only when running. The ticker is keyed by a `runs` counter bumped at duel start and at each resume (dropped while paused). |
| D31 | Clarifications: a seat dead when a duel starts (`start_duel`'s broadcast finds it `Closed`) becomes away like any duel failure (duel starts paused, ticker not started). `Leave` / `Closed` for a seat already away is ignored (deadline unchanged). Sends (`MatchState`, snapshots, `DuelEnded`) skip away seats. Rejoin charges `grace_left = grace_left.saturating_sub(t' − t)`; the other seat's deadline is untouched. Inputs from a rejoined seat are accepted from `seq` 1 (ack reset). The token registry is a `Mutex<HashMap>` in the matchmaker like its queue: routing data, not match state. |
| D30 | Cooldown counts **duel ticks** (`duel_tick`, distinct from the snapshot `tick`): a per-duel tick counter (from 1, frozen while paused); `ready_at` tick per duelist. A frame with a non-finite `move_x`, `move_z`, `yaw` or `pitch` is acknowledged but not applied (no movement, no aim change); `hits` also rejects non-finite aims and positions (no NaN hits). A silent client keeps its last frame (fire held) indefinitely; accepted. |
| D22 | Client (Q8): left click fires (already in `Controls`). Duel status line: `You <h> · Enemy <h> · m:ss` (time counts down locally from `time_left_ms` while running); paused: `Waiting for opponent m:ss` (grace counting down). Healths from the latest snapshot (own entity = `myId`, enemy = the other player), `DUEL_HEALTH` before one arrives. Toast on `duel_ended`: `Duel won — <reason>` / `Duel lost — <reason>`, reasons `eliminated`, `time up`, `opponent didn't return`. No shot effects. |
| D23 | Client rejoin (Q11, Q12): `rejoin_token` kept in `sessionStorage` from `match_started` until `match_ended` / `rejoin_rejected`. Page load with a stored token sends `rejoin` instead of `join`. Socket closing while the last `MatchState` phase is a duel: reconnect (new WebSocket) every 1 s and send `rejoin` on open, until `match_started` arrives, `rejoin_rejected` arrives, or 15 s pass since the close. Failure → clear token, game-over panel `Could not rejoin the match` with Play again. Socket closing in the chess phase: unchanged. Input `seq` keeps counting in the same page; a reloaded page restarts at 1 (server reset `ack` to 0, D19). |
| D24 | `DuelWinner` in `server/src/rules` loses its `#[allow(dead_code)]`; `components::Player.session_id` is updated on rejoin (drop its `dead_code` allow, or drop the field if unused). The stand-in (`DUEL_STAND_IN`, MP-D2) is removed. |
| D25 | Server-only duel logic lives in a pure module `server/src/game/duel.rs` (hitscan, health, cooldowns, tick resolution, timeout decision), unit-tested without tokio; `Match` drives it. |

## Wire protocol (`shared/src/protocol.rs` ↔ `client/src/net/protocol.ts`)

```text
ClientMessage (adds):
  {"type":"rejoin","token":String}

ServerMessage:
  match_started  {match_id, side, opponent_name, rejoin_token}                    (changed)
  match_state.phase duel = {"type":"duel", attacker, defender, arena:"placeholder",
                            entity_id, spawn_pos, spawn_yaw,
                            time_left_ms, waiting_for: Color|null, grace_ms: u64|null}   (changed)
  duel_ended     {winner:"attacker"|"defender", reason:"eliminated"|"timeout"|"abandoned",
                  attacker_health, defender_health}                               (new)
  rejoin_rejected {}                                                              (new)
  snapshot.entities[].kind = {"type":"player","name","health"}                    (changed)

shared:  DUEL_HEALTH = 100 (lib.rs);  movement::ARENA_HALF_SIZE = 30.0 (step clamps x, z)
```

## Expected behaviours (test cases)

Shared / protocol (Rust unit tests; TS movement test in Vitest):

- P1. `{"type":"rejoin","token":"t"}` parses to `ClientMessage::Rejoin { token: "t" }`.
- P2. `MatchStarted` has exactly the keys `type, match_id, side, opponent_name, rejoin_token`.
- P3. Duel phase serialises with `arena`, `time_left_ms`, `waiting_for` (null or `"white"`), `grace_ms` (null or number) plus the existing keys.
- P4. `DuelEnded { winner: Attacker, reason: Timeout, attacker_health: 100, defender_health: 80 }` → `{"type":"duel_ended","winner":"attacker","reason":"timeout","attacker_health":100,"defender_health":80}`.
- P5. `RejoinRejected` → `{"type":"rejoin_rejected"}`.
- P6. Player entity kind serialises `{"type":"player","name":"w","health":100}`.
- P7. `movement::step` from `(29.9, 0, 0)` strafing +x for 1 s → x = 30; from `(0,0,-29.9)` forward at yaw 0 → z = -30 (Rust and TS).

Duel module (`server/src/game/duel.rs`, pure):

- U1. Hitscan hits: shooter at `(0,0,-20)` yaw π pitch 0, target at `(0,0,20)` → hit.
- U2. Misses: target offset sideways by 0.5 (> radius); shooter facing away (yaw 0); pitch 0.5 over the head at distance 40; target behind the shooter.
- U3. Hits the cylinder's top through a steep downward aim (target close, below); a shooter whose eye is inside the target's cylinder hits (distance 0); bottom cap: aiming up from below the target's feet (target raised) hits.
- U4. Cooldown: fire held every tick → shots at duel ticks 1, 9, 17, 25, 33; target health 80, 60, 40, 20, 0.
- U5. Not firing before any frame; a frame with fire then no new frames → keeps firing (held).
- U6. Simultaneous: both fire every tick at each other → both reach 0 on the same tick → `Defender`, `eliminated`, healths `(0, 0)`.
- U8. Non-finite yaw, pitch or positions (NaN, inf) → miss; a non-finite input frame moves nothing and never hits (match-level).
- U7. Timeout decision: `(100, 80)` → attacker; `(60, 100)` → defender; `(70, 70)` → defender.

Match (`#[tokio::test(start_paused = true)]`, white = alice/"w", black = bob/"b"; standard opening `e2e4 d7d5`, white `e4d5` attacks unless stated):

- G1. Duel-start `MatchState` phase: `arena "placeholder"`, `time_left_ms 60000`, `waiting_for null`, `grace_ms null`; the first snapshot has exactly 2 player entities, both `health 100`. (Replaces the stand-in G12.)
- G2. White aims at black (yaw π, pitch 0) with fire held → black's health in snapshots drops to 80, white stays 100. (Match tests do not assume the shot lands on duel tick 1: they wait for the first snapshot with `ack_input_seq` ≥ the fire frame's seq.)
- G3. Attacker wins: white fires until black is at 0 → both get `DuelEnded { attacker, eliminated, 100, 0 }`, then `MatchState` chess: white pawn on d5, e4 empty, no black pawn on d5, black to move, clock running black; no snapshot after the deciding tick.
- G4. Defender wins: black (yaw 0, aiming at white) fires until white is at 0 → `DuelEnded { defender, eliminated, 0, 100 }`, then `MatchState`: e4 empty (attacking pawn removed), black pawn on d5, black to move.
- G5. Timeout tie: nobody fires → nothing at 59.999 s after duel start; at exactly 60 s `DuelEnded { defender, timeout, 100, 100 }`; board as G4.
- G6. Timeout, more health: white fires one shot (one input frame with fire, then frames without) → at 60 s `DuelEnded { attacker, timeout, 100, 80 }`; board as G3.
- G7. Both fire every tick → `DuelEnded { defender, eliminated, 0, 0 }`.
- G8. Health resets: a later duel in the same match starts at 100/100 after the first left a duelist at 20.
- G9. Attacking king loses (FEN, white king captures an undefended piece adjacent to it; black eliminates white) → `DuelEnded`, final `MatchState` (king gone), `MatchEnded { winner: black, reason: king_lost_duel }`.
- G10. Exposed king (FEN: white's capture with a pinned piece fails) → after `DuelEnded` / `MatchState`, black's `legal_moves` are only king captures; black proposes one → **no duel**: final `MatchState` then `MatchEnded { winner: black, reason: king_capture }`.
- G11. En passant starts a duel with `attacker` white pawn, `defender` black pawn; attacker win removes the pawn beside, not on, the target square.
- G12. Clocks paused through a real duel: duel-start and duel-end `MatchState`s have identical clock values (adapts stand-in G15).
- G13. Stand-in-dependent tests (promoting capture G17, offer through a duel G21b, last move through a duel, flag after a duel, slow player after a duel) are rewritten to end the duel by elimination (helper) or timeout.

Grace and rejoin (match level):

- R1. White `Leave`s mid-duel → black gets `MatchState` duel with `waiting_for "white"`, `grace_ms 15000`, `time_left_ms` equal to the time left at that instant; no `MatchEnded`; no snapshots while paused; black's `Input`s are not applied (after resume, black is where it was).
- R2. No return → nothing at 14.999 s; at exactly 15 s black gets `DuelEnded { defender, abandoned, … }`, `MatchState` chess (failed capture applied), `MatchEnded { winner: black, reason: opponent_left }`; task stops.
- R2b. Black (defender) leaves and does not return → `DuelEnded { attacker, abandoned }` to white, capture applied, then `MatchEnded { winner: white, opponent_left }`.
- R2c. Abandoned duel that ends the game on the board (attacking king's owner leaves) → `DuelEnded`, final `MatchState`, `MatchEnded { winner: black, reason: king_lost_duel }` (no `opponent_left`).
- R3. Rejoin in grace: white leaves; 5 s later `Rejoin { white's token, "w2", new tx }` → new channel gets `Assigned(_, White)`, `MatchStarted { side white, opponent_name "bob", same rejoin_token }`, `MatchState` duel `waiting_for null`; black gets `MatchState` `waiting_for null`; snapshots resume to both with healths and positions as before the pause.
- R4. Time limit paused: white leaves at duel time 10 s, rejoins 5 s later, nobody fires → `DuelEnded timeout` at 65 s after duel start.
- R5. Budget: white away 10 s, rejoins, leaves again → black's `MatchState` shows `grace_ms 5000`; white loses `abandoned` 5 s later.
- R6. Takeover (Q15): during a running duel (white present), `Rejoin` with white's token → old white channel gets `Replaced`; new channel gets the rejoin messages; a later `Leave { "w" }` (old session) changes nothing; grace not charged (white's next disconnect shows `grace_ms 15000`).
- R7. Rejoin rejected: unknown token, or a valid token in the chess phase → `RejoinRejected` on the given channel; nobody else gets anything; old seat untouched.
- R8. Both away: white leaves, then black leaves → at white's deadline the task stops; nothing is sent to anyone.
- R9. A seat whose channel closes mid-duel (no `Leave`) → treated as away at the next snapshot or `MatchState` send (replaces MP-G13b's forfeit).
- R13. Both sessions gone while the registry still lists the match (all `MatchHandle`s dropped) → task stops (`recv → None`); `rejoin_handle` then returns `None`.
- R14. White leaves at t0, black at t0+10 (test holds a `MatchHandle`, as the registry's weak one would not keep it alive) → at t0+15 the task stops quietly (D16), nothing sent.
- R10. Resign by the present player during a pause → `MatchEnded { resignation }`.
- R11. After rejoin, `Input { seq: 1 }` from the new session is applied (`ack_input_seq 1`); `Input` from the old session id is ignored.
- R12. Chess-phase `Leave` is still an immediate forfeit (existing MP-G8 kept).

Matchmaker:

- M1. Paired players' `MatchStarted` carry non-empty, different `rejoin_token`s.
- M2. `rejoin_handle(token)` → `Some` for a running match's token, `None` for an unknown token and after the match stopped.

Session (end-to-end WebSocket):

- S1. `match_started` has a `rejoin_token`.
- S2. `rejoin` with an unknown token on a fresh socket → `rejoin_rejected`; that socket can then `join` (`welcome`).
- S3. Pair, reach a duel (white `e2e4`, black `d7d5`, white `e4d5`), drop white's socket, new socket sends `rejoin` with white's token → gets `match_started` (side white) and `match_state` duel with `waiting_for null`; black sees `waiting_for "white"` then `null`.
- S4. `rejoin` after `join` on the same socket → `error "already joined"`.
- S5. Takeover over sockets: white's old socket left open, new socket rejoins → old socket gets `error "rejoined elsewhere"` and no further match messages. (S3/S5 use a short wait helper for socket-close ordering.)

Client (Vitest, pure modules in `client/src/ui/text.ts`):

- T1. `duelStatus({ myHealth: 80, enemyHealth: 60, timeLeftMs: 42_000, waiting: null })` → `You 80 · Enemy 60 · 0:42`; with `waiting: { graceMs: 12_000 }` → `Waiting for opponent 0:12`.
- T2. `duelEndedText(msg, myRole)`: attacker wins, my role attacker, `eliminated` → `Duel won — eliminated`; my role defender → `Duel lost — eliminated`; `timeout` → `… — time up`; `abandoned` → `… — opponent didn't return`.
- T3. `rejoinFailedText()` → `Could not rejoin the match`.
- T4. Pure `client/src/net/rejoin.ts`: `nextRejoinAttempt(closedAt, now)` → retry at `now + 1000` while `now - closedAt < 15000`, else `null` (give up).
- Client wiring: on socket close in a duel it stops sending inputs (`myId` cleared, first-person kept); the rejoin `MatchState` is handled as a duel start (predictor reset to `spawn_pos`, interpolation cleared), so stale pending inputs are dropped and the first snapshot places the player. The present client, on a `MatchState` with `waiting_for` set, stops sending inputs and freezes local movement; on the resume `MatchState` it resets prediction the same way.
- Manual C1: two tabs, capture, click to shoot: healths count down in the status line, toast on duel end, board updated. C2: close the attacker's tab mid-duel, reopen within 15 s in the same tab (reload): duel resumes. C3: wait 15 s instead: other tab sees duel won then `You win — opponent left`.

## Edge cases and errors

- A duelist disconnecting on the same tick it would have won: away is decided by commands (biased select, commands first), so the pause applies before the tick.
- Grace deadline and time limit never both run: the time limit is frozen while anyone is away.
- `Full` channel (stalled but open client) during a duel: still MP-D17 forfeit, not a pause.
- Rejoined client is placed by the first snapshot (it resets prediction to `spawn_pos` from the `MatchState`, then reconciles); camera yaw starts at `spawn_yaw`. Accepted.
- Rejoin arriving when the duel has just ended (chess phase) → rejected; the client then shows `Could not rejoin the match` (it already lost the duel and forfeited).
- A new socket rejoining while the old session's `Leave` is still in flight: the `Leave` names the old session id, unknown after takeover → ignored.
- Token store pruning happens only on lookups and new matches; a few stale entries are harmless.

## Affected files

- `shared/src/protocol.rs`, `shared/src/lib.rs` (`DUEL_HEALTH`), `shared/src/movement.rs` (bound).
- `server/src/game/duel.rs` (new), `mod.rs` (duel phase, pause, grace, rejoin, `DuelEnded`), `systems.rs` (snapshot health, apply inputs returns latest frame), `components.rs` (`Health` or fields), `tests.rs`.
- `server/src/rules/mod.rs` (drop `dead_code` allow).
- `server/src/services/matchmaking.rs` (tokens, registry), `server/src/gateway/session.rs` (Rejoin, Rejoining state, Replaced), `server/src/gateway/mod.rs` (S-tests).
- `client/src/net/protocol.ts`, `client/src/net/connection.ts` (reconnect), `client/src/game/movement.ts` (+ test), `client/src/ui/text.ts` (+ tests), `client/src/ui/hud.ts`, `client/src/main.ts`.
- Docs: `docs/game-design.md` (Disconnects: grace now live in duels with a per-duel budget, chess phase still immediate forfeit until #15; Arena placeholder; Implications for the code), `docs/architecture/README.md`, `CLAUDE.md` (current-code line), `README.md` if it describes the stand-in.

## Implementation order (vertical slices)

Each slice: tests first (RED), code (GREEN), `cargo test --workspace`, clippy, fmt, `npm test`, `npm run build`, commit.

1. **Protocol + shared**: new/changed messages, `DUEL_HEALTH`, arena bound in both movement steps: P1–P7. Existing P3 (`duel_phase_json_shape`), P6 (`match_started_json_shape`) and matchmaker/session tests that destructure `MatchStarted` / `Player` are updated. Server/client compile with placeholder values (`rejoin_token` empty, `health` 100, `time_left_ms` from the stand-in).
2. **Duel module**: `duel.rs` pure: U1–U8.
3a. **Shooting, elimination, time limit in the match**: stand-in removed, health in snapshots, `DuelEnded`, `Duel` phase fields: G1–G7 (FEN helpers via `Match::with_game`).
3b. **Rewritten tests and remaining outcomes**: G8–G13.
4. **Client duel**: status line, `duel_ended` toast, mirror wiring: T1, T2, C1 (the waiting branch is unit-tested only until 5a).
5a. **Away, pause, resume** (server, seats keyed by side D26, `seat_failed` D28, D29): R1, R9, R10, R12 (resume tested via an internal rejoin helper only once 6b exists; here pause only).
5b. **Grace expiry and budget**: R2, R2b, R2c, R8, R14.
6a. **Tokens and registry**: matchmaker tokens, `WeakMatchHandle` registry: M1, M2, R13.
6b. **Rejoin from away**: `MatchCommand::Rejoin`, budget charged on rejoin: R3, R4, R5, R7, R11.
6b2. **Takeover of a present seat**: R6.
6c. **Session**: `Rejoining`, `Replaced`, D27: S1–S5.
7. **Client rejoin**: `sessionStorage`, auto-reconnect (`rejoin.ts`), rejected panel: T3, T4, C2, C3.
8. **Docs** (GLOSSARY: verify **Away**; "rejoin token", "seat", "grace budget", "hitscan" are code-only words).
