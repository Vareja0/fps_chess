# Plan: match phases (chess phase, duel, game over)

Issue: #5. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Match**, **Phase**, **Chess phase**, **Duel**, **Attacker**,
**Defender**, **Chess clock**, **Draw offer**, **Result**, **Side**, **Opponent**), [docs/game-design.md](../game-design.md),
[ADR-0001](../adr/0001-authoritative-rust-server-fixed-tick.md) (match task, fixed tick),
[ADR-0004](../adr/0004-captures-resolved-by-fps-duel.md) (phases), [ADR-0002](../adr/0002-threejs-client-with-hand-mirrored-protocol.md) (TS mirror),
`server/src/rules` from #4 (`ChessGame`), queue/session from #3.

## Goal

Turn a match into a state machine: chess phase (turn-based, clocks) → duel on a capture → back to the
chess phase … → over. The server validates every move with `ChessGame`, keeps chess clocks, handles
resign and draw offers, and tells each player the phase, board, turn, clocks and their legal moves.

## Out of scope

- The real duel (#7), arena (#9), weapons (#8). A **stand-in duel** (D2) is used until #7.
- Reconnect, the 60 s disconnect forfeit and the 15 s duel grace period → #15.
- Client move input / board interaction / orbit camera (#6).
- Detecting a stalled-but-open client (deferred, as in #3).

## Decisions

| # | Decision |
| --- | --- |
| D1 | Disconnect (or `Leave`) at any phase = immediate forfeit: opponent wins, reason `opponent_left`. 60 s rule and reconnect moved to #15 (temporary deviation from docs/game-design.md "Disconnects"). |
| D2 | Stand-in duel until #7: duel phase lasts **5 s** with both players in today's free-roam first person, then the **attacker wins**. |
| D3 | `MatchEnded { result: GameResult }` replaces `MatchEnded { reason }`; `MatchEndReason` removed. `ResultReason` gains `opponent_left`, `resignation`, `timeout`, `draw_agreement`. |
| D4 | `MatchState` per recipient, sent on every change (match start, each applied move, duel start, duel end, draw offer made / cleared): `phase`, `board`, `side_to_move`, `clocks { white_ms, black_ms, running: Option<Color> }` (remaining ms, **floored**, at the moment of sending), `legal_moves` (recipient's; empty if not their turn or not the chess phase), `draw_offer: Option<Color>`. Client counts the running clock down locally. |
| D5 | Draw offer: either player, chess phase only, either turn; open until the opponent accepts, declines, or proposes an accepted move (a capture counts: the offer clears when the capture is **proposed**, so the duel-start `MatchState` has `draw_offer: null`); one open offer at a time: offering while any offer is open (own or opponent's) is a no-op; only the receiver can accept / decline. |
| D6 | Resign: any phase including duel; opponent wins, `resignation` (game-design.md says "during the chess phase"; updated). |
| D7 | Clocks: 10:00 each, no increment; white's starts when the match starts; only the side to move's clock runs, only in the chess phase; paused in duels; running out = loss (`timeout`), always. |
| D8 | Client: mirror; pieces drawn from `MatchState.board` (server no longer sends pieces as entities); status line with phase, turn, both clocks counting down. No move input (#6). Stand-in duel shows today's first person. |
| D9 | `ProposeMove` illegal / out of turn / outside the chess phase → `MoveRejected { reason }` (`illegal` / `not_your_turn` / `wrong_phase`) to the proposer only; state unchanged, no `MatchState`. FPS `Input` outside a duel is dropped (not queued). |
| D10 | Client camera in the chess phase: fixed raised view behind own side looking at the board centre: white `(0, 25, -30)`, black `(0, 25, 30)`. First person in duels, back after. |
| D11 | `MatchStarted { match_id, side, opponent_name }`. During a duel each recipient's phase is `duel { attacker: Piece, defender: Piece, entity_id, spawn_pos, spawn_yaw }`. Players spawn at white `(0,0,-20)` yaw π / black `(0,0,20)` yaw 0 when the duel starts and are despawned when it ends. |
| D12 | The protocol accepts `OfferDraw`, `AcceptDraw`, `DeclineDraw`, `Resign` (no client UI for them yet: exercised by match and session tests). The offerer's own move keeps the offer. Accept / decline with no offer to answer is ignored. |
| D13 | Start order per seat: `Assigned`, `MatchStarted`, `MatchState` (chess phase, white to move, 600 000 ms each, white running). No snapshots until a duel starts. |
| D14 | Snapshots only in the duel phase, containing only player entities. |
| D15 | Session forwards `ProposeMove`, `OfferDraw`, `AcceptDraw`, `DeclineDraw`, `Resign` to the match while InMatch; outside a match they are ignored (like `Input`). |
| D16 | Phase naming: wire `{"type":"chess"}` / `{"type":"duel",…}`, Rust `MatchPhase::Chess` / `MatchPhase::Duel`, matching the glossary's "chess phase". |
| D17 | Delivery: a seat whose channel `is_closed()` is gone; otherwise a snapshot is sent only if its channel has more than **8** free slots (`Sender::capacity() > 8`), so state messages always find room. `MatchState` and `MoveRejected` use `try_send`; `Full` there (client stalled through the reserve) or `Closed` = that seat is gone → forfeit (`opponent_left`, the other wins). `MatchEnded` keeps the bounded `send().await` (1 s) as today. |
| D18 | Flag first: before handling **any** command or tick, if the running clock has reached zero (`elapsed >= remaining`), the game ends with `timeout` and the command is not applied. A `sleep_until(flag deadline)` branch in the match loop ends the game at exactly that instant when nothing else happens. |
| D19 | Session's `match_vanished()` safety net: `SessionEvent::Assigned` carries the seat's side (`Assigned(handle, side)`); the session keeps it while InMatch and reports `MatchEnded { result: { winner: own side, reason: opponent_left } }`. |
| D20 | Draw offer across a duel: the **opponent's** capture clears an open offer when proposed (D5); the **offerer's own** capture keeps it (D12). An offer that survives into a duel stays open through it: `AcceptDraw` / `DeclineDraw` / `OfferDraw` in the duel phase are ignored, and the duel-end `MatchState` still carries it. |
| D21 | Duel end is exact: a `sleep_until(ends_at)` branch (like the flag's) resolves the stand-in at exactly 5 s. The 30 Hz ticker runs **only** in a duel (created at duel start, dropped at duel end). |
| D22 | `MoveRejected` precedence: the flag check (D18) first (game ends, no rejection), then `wrong_phase`, then `not_your_turn`, then `illegal`. |
| D23 | Times are `tokio::time::Instant`. White's clock starts at the start of the match task (`run`), right before the start messages are sent. The match loop's `select!` is `biased;` with commands first. |
| D24 | Duel timing: `ends_at = command handling time + 5 s`. On **every wake** in a duel, if `now >= ends_at` the duel is resolved first and the tick is skipped (so no snapshot is sent at or after `ends_at`). The duel ticker's immediate first tick sends the first snapshot right after the duel-start `MatchState`. |
| D25 | Broadcast failures: a `MatchState` is offered to **both** seats first, then failures are decided: both failed → stop quietly, no `MatchEnded`; one failed → the other wins `opponent_left`. Same rule at match start (announce). |
| D27 | A game ending on a **move** (rules result after a quiet move or after the stand-in resolution) first sends a final `MatchState` (new board, `legal_moves` empty, `clocks.running` null), then `MatchEnded`. Other endings (resign, timeout, draw agreement, leave) send only `MatchEnded`. |
| D28 | `MoveError` → `MoveRejected`: `Illegal` → `illegal`. `GameOver`, `DuelResultMissing`, `UnexpectedDuelResult` cannot occur in `Match` (the task stops at game end; `Match` always passes the right duel argument). |
| D29 | Session: forwarding any new message to a gone match follows the existing `Input` path (go Idle, send the `match_vanished` result). |
| D26 | `next_net_id` and the tick counter keep counting across duels (stale snapshot ids never collide). |

## Wire protocol (`shared/src/protocol.rs`, mirrored in `client/src/net/protocol.ts`)

```text
ClientMessage (adds):
  {"type":"propose_move","move":ChessMove}
  {"type":"offer_draw"} {"type":"accept_draw"} {"type":"decline_draw"} {"type":"resign"}

ServerMessage:
  match_started  {match_id, side, opponent_name}                       (changed: no entity/spawn)
  match_state    {phase, board, side_to_move, clocks, legal_moves, draw_offer}   (new)
     phase  = {"type":"chess"}
            | {"type":"duel","attacker":Piece,"defender":Piece,"entity_id","spawn_pos","spawn_yaw"}
     clocks = {"white_ms","black_ms","running": "white"|"black"|null}
     board  = 8-element array (ranks 1..8) of 8-element arrays (files a..h) of null | {"color","kind"}
  move_rejected  {reason: "illegal"|"not_your_turn"|"wrong_phase"}       (new)
  match_ended    {result: GameResult}                                    (changed)
  snapshot, welcome, pong, error                                          (unchanged)
```

`shared::chess::Board` gets `#[serde(transparent)]` so it serialises as the bare array. The Rust field
`mv` is renamed to `"move"` in JSON.

## Server design (`server/src/game/mod.rs`)

```rust
enum MatchPhase {
    Chess,
    Duel { mv: ChessMove, attacker: Piece, defender: Piece, ends_at: Instant },
}
struct Clocks { remaining: [Duration; 2] /* by side */, running_since: Option<Instant> }
```

- The wire phase type is `PhaseView` (`Chess` / `Duel { attacker, defender, entity_id, spawn_pos, spawn_yaw }`), distinct
  from the server's `MatchPhase`. "Over" (glossary **Phase**) is not a variant: it is the task having stopped after `MatchEnded`.
- `EntityKind::Piece`, its JSON test, the TS `piece` entity kind and `scene.ts`'s piece-from-entity code are removed.
- Constants: `STATE_RESERVE = 8` (D17), checked against the 64-slot seat channels (`EVENT_BUFFER` in the session, 64 in tests);
  `DUEL_STAND_IN = 5 s`; `CLOCK_START = 600 s`.
- `Match` owns a `ChessGame`, `MatchPhase`, `Clocks`, `draw_offer: Option<Color>` and two seats; the hecs world
  holds only player entities, and only during a duel (`Client.entity`/`net_id` become `Option`). `ChessPiece`
  component and piece snapshots are removed.
- `MatchCommand` gains `ProposeMove { session_id, mv }`, `OfferDraw`, `AcceptDraw`, `DeclineDraw`, `Resign`
  (each `{ session_id }`).
- Loop (`biased;`): commands; the 30 Hz ticker (only in a duel: steps, snapshots); `sleep_until(ends_at)` (only in a
  duel, D21); `sleep_until(flag deadline)` (only while a clock runs). D18 check first on every wake.
- Proposing: `rules.check_move` → `Quiet` → `play(mv, None)`; `Capture{attacker, defender}` → duel phase;
  `KingCapture` → `play(mv, None)` (unreachable until #7, still wired). Stand-in resolution →
  `play(mv, Some(DuelWinner::Attacker))` (a promoting capture promotes).
- Clock accounting: charge `now - running_since` to the running side on every turn / phase change, then start the
  next clock (or none in a duel).
- Duel start: spawn both players, clear each seat's pending inputs (seq / ack keep counting across duels);
  duel end: despawn, clear pending.
- Game end (any reason): `MatchEnded { result }` to each seat (bounded), stop the task (after a final `MatchState` when the game ended on a move, D27).
- Test-only `Match::with_game(id, white, black, ChessGame)` starts from a FEN position (used by G17 and other position-dependent tests).

## Expected behaviours (test cases)

Protocol (JSON, `shared`):

- P1. `ClientMessage` parses `{"type":"propose_move","move":{"from":{"file":4,"rank":1},"to":{"file":4,"rank":3},"promotion":null}}`, `{"type":"offer_draw"}`, `{"type":"accept_draw"}`, `{"type":"decline_draw"}`, `{"type":"resign"}`.
- P2. `MatchState` (chess phase, standard board) serialises with `"phase":{"type":"chess"}`, `"clocks":{"white_ms":600000,"black_ms":600000,"running":"white"}`, `"draw_offer":null`, `"side_to_move":"white"`, `"board"` an 8-element array whose `[0][4]` is `{"color":"white","kind":"king"}` and `[3][3]` is `null`.
- P3. Duel phase serialises with `"type":"duel"`, `"attacker":{"color":"white","kind":"pawn"}`, `"defender":{"color":"black","kind":"pawn"}` and `entity_id`, `spawn_pos`, `spawn_yaw` keys.
- P4. `MoveRejected { reason: NotYourTurn }` → `{"type":"move_rejected","reason":"not_your_turn"}`.
- P5. `MatchEnded { result: {winner: white, reason: resignation} }` → `{"type":"match_ended","result":{"winner":"white","reason":"resignation"}}`.
- P6. `MatchStarted` has exactly the keys `type, match_id, side, opponent_name`.

Match (`#[tokio::test(start_paused = true)]`; white = alice/"w", black = bob/"b"; observe each channel). The 1 s
`next_event` helper is kept for ordinary waits; G10, G14 and others that wait longer use `next_event_within(d)`;
"nothing arrives" assertions use `tokio::time::advance` (or sleep) then `try_recv` being `Empty`.

- G1. Start: each seat gets `Assigned`, `MatchStarted { side, opponent_name }`, `MatchState` with phase `chess`, standard board, white to move, clocks 600000/600000 running white, `draw_offer null`; white's `legal_moves` has 20 moves, black's is empty.
- G2. No snapshots in the chess phase (advance 1 s; assert nothing arrives).
- G3. White proposes `e2e4` → both get `MatchState`: pawn on e4, black to move, black's `legal_moves` 20, white's empty, running black.
- G4. Black proposes on white's turn → black gets `MoveRejected not_your_turn`; white gets nothing.
- G5. White proposes `e2e5` → `MoveRejected illegal` to white only.
- G6. A session not seated proposing / offering / resigning → ignored, nobody gets anything.
- G7. Fool's mate `f2f3 e7e5 g2g4 d8h4` → both get a final `MatchState` (queen on h4, no legal moves, no clock running) then `MatchEnded { winner: black, reason: checkmate }`; task stops.
- G8. White sends `Leave` in the chess phase → black gets `MatchEnded { winner: black, reason: opponent_left }`; task stops. #3's leave / closed-channel / slow-player tests are kept, adapted to the new result format and to running in a duel where they rely on snapshots.
- G9. Clock: advance 3 s, white plays `e2e4` → `clocks.white_ms == 597_000`, `black_ms == 600_000`, running black.
- G10. Flag: nobody moves → `MatchEnded { winner: black, reason: timeout }` at exactly 600 s (nothing at 599.999 s).
- G11 (unit test, the real check): the command handler is called directly with the running clock 601 s old and a legal move → result `timeout`, move not applied. Integration level: G10 only.
- G12. Capture → duel: after `e2e4 d7d5`, white proposes `e4d5` → both get `MatchState` with phase `duel { attacker: white pawn, defender: black pawn, … }`: white's own `spawn_pos (0,0,-20)` / `spawn_yaw π`, black's `(0,0,20)` / `0`; `entity_id`s differ and each matches a player entity in the following snapshots; `clocks.running null`; board unchanged; snapshots start with exactly 2 player entities.
- G13. During the duel: `ProposeMove` → `MoveRejected wrong_phase`; `Input` moves the sender's player (seen in snapshots). (Offers during a duel: G22, slice 6.)
- G13b. A seat whose channel closes mid-duel (no `Leave`) → the other wins `opponent_left` at the next snapshot send.
- G14. Stand-in resolution: at exactly 5 s after duel start (D21) both get `MatchState` phase `chess`: white pawn on d5, no black pawn, black to move, running black; snapshots stop; no chess-phase `MatchState` before 5 s.
- G15. Clocks paused: white's and black's ms are identical in the duel-start and duel-end `MatchState`s.
- G16. `Input` sent in the chess phase is not applied: after the duel starts, white's first snapshot shows white at its spawn and `ack_input_seq` unchanged.
- G17. Promoting capture: a position (via moves) where white plays a promoting capture; after the stand-in, a white queen stands on the capture square.
- G18. Resign in the chess phase (either side, either turn) → `MatchEnded { winner: other, reason: resignation }`; resign during a duel → same.
- G19. Draw: white offers → both get `MatchState { draw_offer: white }`; black accepts → `MatchEnded { winner: null, reason: draw_agreement }`.
- G20. Decline: white offers, black declines → both get `MatchState { draw_offer: null }`; game continues.
- G21. Moves and offers: white offers on white's turn, white plays `e2e4` → `draw_offer == white`; black plays `e7e5` → `draw_offer == null`. Black capturing while white's offer is open → duel-start `MatchState` has `draw_offer null`.
- G21b. Offerer's capture keeps the offer (D20): white offers, white captures → duel-start `MatchState.draw_offer == white`; black `AcceptDraw` during the duel is ignored; duel-end `MatchState.draw_offer == white`; black accepts then → `MatchEnded draw_agreement`.
- G4b. Rejection precedence (D22): black proposes an illegal move on white's turn → `not_your_turn`; white proposes anything during a duel → `wrong_phase`.
- G7b. Threefold through the match: `g1f3 g8f6 f3g1 f6g8` twice → `MatchEnded { winner: null, reason: threefold_repetition }`.
- G22. Ignored (no message to anyone): white accepts its own offer; black accepts / declines with no offer; white offers twice; black offers while white's offer is open; any offer during a duel.
- G23. Delivery reserve: during a duel, black's channel is never drained → snapshots to black stop while ≤ 8 slots are free; at duel end black still receives the `MatchState` once drained (no forfeit).
- G24. A seat whose `MatchState` cannot be delivered (`Closed`) → other side wins `opponent_left`.
- G25. `Assigned` carries the seat's side (white's `Assigned` says white).
- G26. Both seats `Closed` at start → task stops quietly, nothing sent (keeps #3's "both gone" test).

Existing #3 match tests: `players_spawn_behind…`, `inputs_move_the_senders_player…`, `inputs_with_an_already_applied_seq…`,
`inputs_from_a_session_not_in_the_match…`, `a_slow_player_with_a_full_queue…`, `a_player_whose_session_vanishes_mid_match…`,
`match_ended_reaches_a_slow_player…` need players or snapshots: they are **removed in slice 2a** and rewritten against
a duel in slice 5 (their behaviour is covered there by G12, G13, G16, G23 plus a vanished-session-in-duel test).
`each_player_is_told_side…` becomes G1; leave / both-gone tests become G8 / G26 in slice 3.

Test notes: G9 / G10 read the start messages first, then `advance`. G11 can only observe the end result at the
match level; a unit test calls the command handler directly with `Clocks.running_since` 601 s in the past and checks
the move is not applied and the result is `timeout`.

Session (end-to-end WebSocket):

- S1 (updated). Two clients join → `welcome`, `match_started` (`side`, `opponent_name`, no `entity_id`), `match_state`.
- S2 (updated). One disconnects → the other gets `match_ended` with `result: {winner: own side, reason: "opponent_left"}`.
- S7. White sends `propose_move e2e4` → both get `match_state` with black to move.
- S8. `propose_move` before any match → no reply.
- S9. White sends `resign` → both get `match_ended` (`resignation`); white can `join` again (session back to Idle).
- Other #3 S-tests keep passing (adapted to `result`).

Client result text (slice 7): win `You win — <reason>`, loss `You lose — <reason>`, draw `Draw — <reason>`, reasons
written as `checkmate`, `king captured`, `king lost its duel`, `stalemate`, `threefold repetition`, `fifty-move rule`,
`only kings left`, `opponent left`, `resignation`, `time`, `agreement`. `move_rejected` is logged to the console (no UI until #6).

Client (typecheck + manual): C4 a capture → both tabs switch to first person (pointer-lock overlay shown), 5 s later back to the board view with the capture applied; C1 one tab waits; C2 two tabs: each sees the board from its own side (fixed raised camera), status `You are White vs …`, whose turn, both clocks with the running one counting down; C3 closing a tab shows the result in the other (`You win — opponent left`).

## Edge cases and errors

- Resign or leave during a duel ends the game; the duel is abandoned.
- A flood of commands can delay ticks / timers (biased select); D18's check on every wake bounds the flag error. Accepted.
- Real disconnects always reach the match as `Leave` from the session, so "noticed at the next send" only matters in tests.
- A capture that ends the game (e.g. mates) when applied after the stand-in: a final `MatchState` with the new board, then `MatchEnded` (D27).
- Stand-in: the attacker never loses, so `king_lost_duel` / exposed king cannot occur until #7.
- A seat closed between messages in the chess phase is noticed at the next `MatchState` send (D17) or via `Leave`.

## Affected files

- `shared/src/protocol.rs`: messages above; `MatchEndReason` removed.
- `shared/src/chess.rs`: `ResultReason` + 4; `#[serde(transparent)]` on `Board`.
- `server/src/game/mod.rs`, `systems.rs`, `components.rs`: phases, clocks, `ChessGame`, players only in duels; `ChessPiece` removed.
- `server/src/gateway/session.rs`: forward new client messages (D15); remember side for D19.
- `server/src/main.rs`: drop `#[allow(dead_code)]` on `mod rules` (it is used now).
- `client/src/net/protocol.ts`, `client/src/main.ts`, `client/src/render/scene.ts`, `client/src/ui/hud.ts`.
- Docs: ADR-0001 (one-line note: the fixed tick drives only the duel phase since #5); `docs/architecture/README.md` (also: the fixed tick drives only the duel phase; the chess phase is event-driven with clock timers); `docs/game-design.md` (resign allowed in duels; Disconnects: immediate forfeit until #15; "Implications for the code" updated); `GLOSSARY.md` (**Piece** no longer cites `ChessPiece`; **Draw offer** "until the opponent accepts, declines or moves"; **Phase** "over" = match ended; add **Forfeit**: losing because you left the match; (the **Phase** and **Draw offer** lines already exist in the working tree); "flag", "stand-in duel" and "seat" are code-only words); README two-tab description; `CLAUDE.md` skeleton line.

## Implementation order (vertical slices)

Each slice: tests first, `cargo test`, clippy, `npm run build` green, commit. The running app may be broken
between slice 1 and the end of slice 2; it works from the end of slice 2 on.

1. **Protocol**: messages, reasons, `Board` transparent + P1–P6; TS mirror; server and client adapted only to compile (existing tests updated).
2a. **Chess phase, server**: `ChessGame` in `Match`, `Clocks` (struct, charging on turn change, values sent), start `MatchState` (D13), `ProposeMove` with rejections (D22, D28), quiet moves, no players / snapshots / pieces in ECS outside duels, `Assigned(handle, side)`; session forwarding (D15): G1–G6, G4b, G25, S1, S7, S8.
2b. **Chess phase, client**: board drawn from `MatchState`, fixed camera (D10); piece entities removed from the client.
3. **Game end**: rules results, leave, D17 / D25 delivery, D19: G7, G7b, G8, G24, G26, S2.
4. **Flag**: flag branch and D18 checks: G9–G11.
5a. **Stand-in duel, server** (G13b too): duel phase, players, snapshots with reserve, inputs, resolution (D21, D24), `Match::with_game`, removed #3 tests rewritten.
5b. **Stand-in duel, client**: on duel-start `MatchState` set `myId`, `predictor.reset(spawn_pos)`, `interp.clear()`, yaw/pitch, show the pointer-lock overlay; on duel end and on `match_ended` clear `myId` (stop inputs), clear interpolation and player meshes, release pointer lock; input `seq` keeps counting across duels: G12–G17, G23, C4.
6. **Resign and draw offers**: G18–G22, G21b, S9.
7. **Client status**: status line with turn and clocks, result text: C1–C3.
8. **Docs**.
