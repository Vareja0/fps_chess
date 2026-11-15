# Plan: two-player matches with side assignment

Issue: #3. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Match**, **Queue**, **Opponent**, **Side**, **Session**),
[ADR-0001](../adr/0001-authoritative-rust-server-fixed-tick.md) (match = one task, reached via `MatchCommand`; the
matchmaker's `Mutex` guards the queue, not match state, so "no locks on match state" still holds),
[ADR-0004](../adr/0004-captures-resolved-by-fps-duel.md) (match = exactly two players).

## Goal

Replace the shared free-roam lobby with a **queue** that pairs players two at a time into their own
**match**, one white and one black, and tells each player their side.

## Out of scope

- Chess phase, duels, game-over by chess result (#5, #7). The match stays free-roam first-person for now.
- Reconnect, grace periods, 60 s forfeit (#5, #7). A player who leaves is gone.
- Queue shared across server processes (Redis). Queue is in memory in one process.
- Invite links / private rooms.
- Client "play again" button (server supports re-`Join`; client UI says "reload").
- Detecting a stalled client (socket open, never reading): a persistently full channel is not treated as leaving; a timeout is deferred to #5/#7.
- The glossary's **Match** ("from first move to game over") describes the target game; in this issue a match is still free-roam with no moves. Intentional interim.

## Decisions (from the planning interview)

| # | Decision |
| --- | --- |
| D1 | `Join` is answered with `Welcome { session_id, tick_rate }`, sent by the **session itself** before it enters the queue. It means "you are queued". `entity_id` moves out of `Welcome`. |
| D2 | On pairing, each player gets `MatchStarted { match_id, side, opponent_name, entity_id, spawn_pos, spawn_yaw }`. `spawn_pos`/`spawn_yaw` let the client start prediction and camera at the right place and facing (yaw comes from client inputs, so without it white's first input would turn it to yaw 0). |
| D3 | `MatchEnded { reason }`, `reason` = `opponent_left` (only reason for now; snake_case JSON). |
| D4 | A queued session that disconnects is removed from the queue and never paired. |
| D5 | When one player leaves a match, the match ends immediately: the remaining player gets `MatchEnded { reason: opponent_left }` (only if its channel is still open) and the match task stops. No automatic re-queue. |
| D6 | "Leaving" a match means either a `MatchCommand::Leave` or the match finding that player's session channel **closed** (`TrySendError::Closed` when sending `Assigned`, `MatchStarted`, or any snapshot). A **full** channel (`TrySendError::Full`, slow client) is not leaving: the snapshot is dropped as today. Both kinds of leaving are handled identically. If both players are gone at the same time, the task stops and sends nothing. |
| D17 | `MatchEnded` must not be lost to a full buffer: the match sends it with `send().await` bounded by a 1 s timeout (the task is ending anyway), unlike snapshots which use `try_send`. |
| D18 | Safety net: if a session in InMatch finds `handle.send` failing (match task gone) and has not forwarded a `MatchEnded`, it sends the client `MatchEnded { reason: opponent_left }` itself and goes Idle. |
| D19 | The client receives `MatchEnded` **exactly once** per match, and nothing from a match after it. Mechanism (D20): when the session goes Idle it drops its event receiver, so late snapshots or a late real `MatchEnded` (after D18 fired) have nowhere to arrive. A `Leave` after D18 is impossible: Idle holds no match handle. |
| D20 | **Fresh event channel per `Join`.** On each `Join` the session creates a new `mpsc::channel::<SessionEvent>(64)` and gives the sender to the matchmaker; Idle holds no receiver. A new match therefore always starts on an empty buffer, so `Assigned`/`MatchStarted` cannot hit `Full`, whatever the previous match left behind. |
| D7 | After `MatchEnded`, the session is back to idle; a new `Join` on the same socket re-queues it. |
| D8 | `Join` while queued or in a match → `Error { message: "already joined" }`, no state change. |
| D9 | Pairing is FIFO: the two longest-waiting live sessions are paired. |
| D10 | Side assignment is a fair 50/50 coin per match, independent of queue order. Coin injectable for tests: `true` = first-queued plays white. |
| D11 | Each match gets a random UUID `match_id`, included in `MatchStarted` and in server logs. |
| D12 | Spawns: white at `(0, 0, -20)` yaw `π`; black at `(0, 0, 20)` yaw `0` (yaw 0 looks toward -z; board spans ±16; white's back rank is at -z). |
| D13 | Client status text in a dedicated HUD element: `Waiting for opponent…`, `You are White vs <name>` / `You are Black vs <name>`, `Opponent left — reload to play again`. |
| D14 | Shared lobby (`OnceLock` match) removed. |
| D15 | Names: `opponent_name` is the opponent's sanitised display name from `auth::guest` (empty → `guest`). Duplicate names are allowed. |
| D16 | Side type reuses `chess::Color` (`"white"`/`"black"`); no new enum. |

## Session states

| State | Holds | Entered when | On socket close |
| --- | --- | --- | --- |
| Idle | nothing | socket opens; or session forwards `MatchEnded` (drops receiver and handle) | nothing |
| Queued | fresh event receiver (D20) | client sends `Join` while Idle: session creates the channel, sends `Welcome`, calls `matchmaker.join` | `matchmaker.leave(session_id)` |
| InMatch | receiver + `MatchHandle` | session receives `SessionEvent::Assigned(handle)` | `handle.send(Leave)` |

`Join` while Queued or InMatch → `Error "already joined"`. `Input` while not InMatch → ignored.
InMatch → Idle also happens via D18 (match task gone without a forwarded `MatchEnded`).

## Event order per session channel

The matchmaker only builds and spawns the match. The **match task**, first thing on start, sends to each seat in this order:

1. `SessionEvent::Assigned(handle)`
2. `SessionEvent::ToClient(MatchStarted { … })`
3. then snapshots every tick.

Because one channel is FIFO, the session always stores the handle before the client sees `MatchStarted`, so the client's first `Input` is never dropped. `MatchStarted` always precedes snapshots, so the 64-slot outbound buffer is empty when it is sent. If sending `Assigned` or `MatchStarted` finds a closed channel, that player has left (D6). The last event a seat can receive is `MatchEnded`, sent with a bounded `send().await` (D17).

## Expected behaviours (test cases)

Protocol (`shared`, JSON shape):

- P1. `MatchStarted { match_id: "m", side: White, opponent_name: "bob", entity_id: 3, spawn_pos: [0,0,-20], spawn_yaw: 0.0 }` serialises to `{"type":"match_started","match_id":"m","side":"white","opponent_name":"bob","entity_id":3,"spawn_pos":[0.0,0.0,-20.0],"spawn_yaw":0.0}`.
- P2. `MatchEnded { reason: OpponentLeft }` serialises to `{"type":"match_ended","reason":"opponent_left"}`.
- P3. `Welcome { session_id: "s", tick_rate: 30 }` serialises to `{"type":"welcome","session_id":"s","tick_rate":30}`.

Match (`server/src/game/mod.rs`; `#[tokio::test]` where the task is spawned; "task stopped" = `handle.is_closed()` becomes true, awaited with a 1 s timeout):

- G1. `Match::new` spawns white at `(0,0,-20)` yaw `π`, black at `(0,0,20)` yaw `0`, plus 32 pieces.
- G2. After spawn, white's channel receives exactly `Assigned`, then `MatchStarted { side: white, opponent_name: <black's name>, entity_id: <white's>, spawn_pos: [0,0,-20], spawn_yaw: π }`, then snapshots. Black symmetric.
- G3. Inputs move the sender's player and advance its ack (existing behaviour, now for seated players).
- G4. Inputs from a session not seated in the match are ignored.
- G5. White sends `Leave` → black receives `MatchEnded { opponent_left }`; task stops.
- G6. A `Leave` for an unknown session is ignored; match continues.
- G7. White's receiver is dropped before the match starts → black receives `Assigned`, `MatchStarted`, then `MatchEnded { opponent_left }`; task stops. (On start the task first `try_send`s `Assigned` + `MatchStarted` to **both** seats, noting any `Closed`, and only then handles the closed seats as leaving.)
- G8. White's receiver is dropped mid-match (no `Leave`) → on the next tick black receives `MatchEnded { opponent_left }`; task stops.
- G9. Both receivers dropped before start → task stops; no panic.
- G10. Test seat channels have capacity 64. Black's receiver is alive but never drained; advance ticks (`tokio::time::pause()` + `advance`) until black's sender reports `capacity() == 0`, then 5 more ticks → match continues; black is not treated as having left (white still receives snapshots).
- G11. Black's channel is full, then white sends `Leave`, then black's receiver is drained within the 1 s timeout → black receives `MatchEnded { opponent_left }` after the buffered snapshots (D17).

Existing tests replaced: `inputs_move_player_and_advance_ack` and `stale_inputs_are_ignored` become seated-player versions (G3 plus the stale-`seq` check); `leave_despawns_player` is replaced by G5; the "first message is `Welcome`" assertion is replaced by G2; `board_spawns_32_pieces` folds into G1.

Matchmaker (`server/src/services/matchmaking.rs`; `#[tokio::test]`; observe each session's channel):

- M1. A joins → A's channel receives nothing.
- M2. A then B join → each receives `Assigned` then `MatchStarted`; same `match_id`; opposite sides; each other's name as `opponent_name`.
- M3. Coin `true`: A white, B black. Coin `false`: A black, B white.
- M4. A, B, C join → A+B paired; C receives nothing. D joins → C+D paired, different `match_id`.
- M5. A joins, `leave(A)`, B joins → B receives nothing. C joins → B+C paired.
- M6. A joins, A's receiver dropped (no `leave`), B joins → B receives nothing; C joins → B+C paired.
- M7. `leave` of an unknown or already-paired session is a no-op.

Session (end-to-end over a real WebSocket against `gateway::router` on `127.0.0.1:0`, using `tokio-tungstenite`; in-crate `#[cfg(test)]` module because `server` is a binary crate):

Every S-test reads messages until the expected one arrives, skipping snapshots, with a 2 s overall timeout that fails the test.

- S1. Two clients `Join` → each receives `Welcome`, then `MatchStarted`; same `match_id`; opposite sides.
- S2. One client closes its socket → the other receives `MatchEnded { reason: "opponent_left" }`.
- S3. After `MatchEnded`, that client sends `Join` → receives `Welcome` (not `Error`).
- S4. `Join` twice in a row → second reply is `Error { message: "already joined" }`.
- S5. After `MatchEnded`, no further snapshot and no second `MatchEnded` reach that client within 300 ms (D19).
- S6. After `MatchEnded`, the client rejoins and a fresh opponent joins → the client receives `Welcome`, then `MatchStarted` for the new `match_id` (D20; nothing from the old match in between).

Client (manual check, plus `npm run build` typecheck):

- C1. One tab: status shows `Waiting for opponent…` (set on `welcome`).
- C2. Second tab: `You are White vs …` / `You are Black vs …`; white's camera starts at `(0, 1.7, -20)`, black's at `(0, 1.7, 20)`, both looking level toward the board centre. (`spawn_pos.y` is 0; the 1.7 is the existing `EYE_HEIGHT` added in `GameScene.setView`, not added again.)
- C3. Close one tab: the other shows `Opponent left — reload to play again`.

## Edge cases and errors

- Pairing skips queued sessions whose channel is closed (M6); a live session keeps its queue position.
- A session that dies between pairing and reading `Assigned` never sends `Leave`; the match detects its closed channel (G7/G8).
- After the match has ended, nothing more is sent; a late `Leave` or closed channel cannot trigger a second `MatchEnded`, because the task has stopped.
- Matchmaker lock is held only for queue operations, never across `.await`; `Match::spawn` is synchronous.
- Client on `match_started`: `myId = entity_id`, `predictor.reset(spawn_pos)` (no pending inputs), `interp.clear()`, `controls.yaw = spawn_yaw`, `controls.pitch = 0`.
- Client on `match_ended`: `myId = undefined` (stops sending inputs), `predictor.reset(current pos)`, `interp.clear()`. `Controls.seq` keeps increasing across matches; fine, because a new match's ack starts at 0.
- Status text is set with `textContent` (opponent name is user-supplied).
- Single `select!` loop: a slow `sink.send` to one client stalls only that client's own reads (its inputs and pings). Accepted; it affects nobody else.
- D17's bounded `send().await` can stall the ending match task for up to 1 s. Accepted: the match is ending and the other player has already left.

## Affected files and interfaces

`shared/src/protocol.rs`
- `ServerMessage::Welcome { session_id: String, tick_rate: u32 }`.
- `ServerMessage::MatchStarted { match_id: String, side: Color, opponent_name: String, entity_id: NetId, spawn_pos: [f32; 3], spawn_yaw: f32 }`.
- `ServerMessage::MatchEnded { reason: MatchEndReason }`; `pub enum MatchEndReason { OpponentLeft }` (snake_case).

`server/src/game/mod.rs`
- `pub enum SessionEvent { ToClient(ServerMessage), Assigned(MatchHandle) }`.
- `pub struct Seat { pub session_id: String, pub name: String, pub tx: mpsc::Sender<SessionEvent> }`.
- `Match::new(match_id: String, white: Seat, black: Seat) -> Match`; `Match::spawn(self) -> MatchHandle`.
- `MatchCommand` loses `Join`; keeps `Input`, `Leave`.
- `MatchHandle::is_closed(&self) -> bool`.

`server/src/services/matchmaking.rs`
- `Matchmaker::new()` (coin = `rand::random::<bool>`), `Matchmaker::with_coin(impl Fn() -> bool + Send + Sync + 'static)`.
- `Matchmaker::join(&self, session_id: String, name: String, tx: mpsc::Sender<SessionEvent>)`, `Matchmaker::leave(&self, session_id: &str)`.
- Internals: `Mutex<VecDeque<Seat>>`.

`server/src/gateway/session.rs`: one `select!` loop over the socket and the session's `SessionEvent` receiver; the separate writer task goes away; states per the table above.

`server/src/storage/mod.rs`: `#[cfg(test)] Storage::none()`. `server/src/main.rs`: unchanged apart from types (tests build `AppState { matchmaker, storage: Storage::none() }` and call `gateway::router`).

`server/Cargo.toml`: `rand = "0.8"`; dev-dependencies `tokio-tungstenite = "0.29"` (same tungstenite as axum 0.8 in `Cargo.lock`) and `tokio = { version = "1", features = ["test-util"] }` (for `pause`/`advance`).

Tests use `tokio::time::pause()` where a wait is on the tick clock, to avoid flakiness.

`client/index.html` (status element), `client/src/ui/hud.ts` (`setStatus(text)`), `client/src/net/protocol.ts` (mirror), `client/src/main.ts` (handle `welcome` / `match_started` / `match_ended`; set `myId`, `controls.yaw`, reset predictor/interpolator), `client/src/game/prediction.ts` (`reset(pos)`), `client/src/game/interpolation.ts` (`clear()`).

Docs: `docs/architecture/README.md` (lines 7 and 33: lobby wording, matchmaking row, session loop), `docs/game-design.md` (line 146: "free-roam lobby"), `README.md` (two tabs now pair into a match), `CLAUDE.md` (line 6: skeleton = free-roam two-player match, not lobby), `docs/adr/0004-…` (Consequences: the lobby "will be replaced" → "was replaced in #3"). "Lobby" must not remain anywhere except that historical ADR note (glossary: avoid), including module doc comments in `server/src/services/matchmaking.rs` and `server/src/gateway/session.rs`.

## Implementation order (vertical slices)

Every slice ends with `cargo test --workspace`, clippy, and `npm run build` green. The running app (two tabs) works at the end of slice 2 and every slice after.

1. **Protocol, additive**: add `MatchStarted`, `MatchEnded`, `MatchEndReason` + P1–P2, and their TS mirrors. `Welcome` keeps `entity_id` for now. Nothing sends the new messages yet.
2. **Switchover**: one atomic step, because `server` is a single binary crate and the old lobby API (`Match::new()`, `MatchCommand::Join`, `assign`) cannot be removed piecemeal.
   - RED: write G1–G4 and M1–M4 (they do not compile yet; that is the expected failure), plus the session test harness (`Storage::none`, `tokio-tungstenite`, router on `127.0.0.1:0`) and S1.
   - GREEN, one commit: `SessionEvent`, `Seat`, `Match::new(id, white, black)`, spawns, event order; `Matchmaker` queue with FIFO pairing and coin; lobby (`assign`, `OnceLock`) removed (D14); session as one `select!` loop with Idle/Queued/InMatch, sending `Welcome` itself, using `matchmaker.join`; `Welcome` drops `entity_id` (P3); existing match tests replaced as listed above.
   - Session channel is created per `Join` (D20) from this slice on.
   - Client in the same slice: new `Predictor.reset(pos)` (sets `pos`, clears pending inputs) and `Interpolator.clear()` (empties the buffer); `Welcome` mirror without `entity_id`; on `match_started`: `myId`, `predictor.reset(spawn_pos)`, `interp.clear()`, `controls.yaw = spawn_yaw`, `controls.pitch = 0`. Two tabs work at the end of this slice.
   - Suite is green only at the end of the slice.
3. **Match end**: `Leave` and closed-channel handling, `Full` ≠ leave, `MatchEnded` via bounded `send().await`, `is_closed`: G5–G11; session forwards `MatchEnded`, drops its receiver and goes Idle (D19): S2, S5.
4. **Queue and session edge cases**: `leave`, dead-session skipping: M5–M7; session calls `leave` on disconnect while Queued; D18 safety net; re-`Join` after `MatchEnded`; `already joined`: S3, S4, S6.
5. **Client status**: status element + `setStatus` (`welcome` / `match_started` / `match_ended`); on `match_ended`: `myId = undefined`, `predictor.reset(current)`, `interp.clear()`: C1–C3.
6. **Docs**: architecture, game-design, README, CLAUDE.md, ADR-0004.
