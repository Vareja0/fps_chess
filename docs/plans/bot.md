# Plan: play against a bot

Issue: #89. ADR: [ADR-0015](../adr/0015-bot-plays-as-a-virtual-seat.md). Glossary: **Bot**, **Difficulty**, **Duel odds**.

## Goal

A player alone starts a full match against a **Bot** from the Play page: chess with clocks under the chosen **Time
control**, every capture a duel, game over and rematch. The bot plays both phases through the same commands and
inputs as a player, sees only what a player sees, and its **Difficulty** (Easy, Normal, Hard) visibly changes both its
chess and its duels.

## Out of scope

- Recording bot matches anywhere (rating, played/won counts, `matches` / `duels` rows, History). A "vs bot" History
  entry is a later issue (D2).
- Separate chess and duel difficulty sliders; an adaptive difficulty (D3).
- An external chess engine; opening books; tablebases (D4).
- Authored cover points in the arena layouts (D6).
- A bot in the **Queue** or in a private match (D11). Bot vs bot matches for players.

## Decisions

| # | Decision |
|---|---|
| D1 (Q1) | The bot is a **virtual seat** (ADR-0015): a bot task behind an ordinary `Seat` whose `tx` it reads. It receives the same `SessionEvent`s as a player's session: `Assigned(handle, side)` (it keeps the handle for its commands), `ToClient(ServerMessage)` (it acts on `MatchStarted`, `MatchState`, `Snapshot`, `DuelEnded`, `MoveRejected`, `MatchEnded`, `RematchAvailable`, `RematchOffered`, `RematchClosed`; others are ignored) and `Replaced` (stop; never happens, its token is not registered). It answers with `MatchCommand`s through the handle. `Match` and `Duel` do not branch on it; the one addition is `Seat::bot: Option<Difficulty>`, kept per side like `accounts` (so `into_rematch` carries it) and used only to fill the opponent's `MatchStarted.opponent_bot` (D9). **Lifecycle**: `Assigned` (new match, incl. a rematch on the same `tx`) resets the bot's side, mirror, duel brain, opponent duel counts and any running search; only `seq` keeps counting (D13). A duel-phase `MatchState` builds a `DuelBrain` only when none is live for that duel (a pause, rejoin or draw-offer broadcast resends the state and must not rebuild it); the brain is dropped on `DuelEnded`. At most one search runs at a time; a repeated `MatchState` for the same position starts none. The task is a `tokio::select!` loop: it keeps draining events while a search runs on a blocking thread (D4), so draw offers are declined at once and snapshots never pile up. |
| D2 (Q2) | A bot match is built with `recording_to(None)`: never rated, never recorded, not in History, for guests and accounts alike. |
| D3 (Q3) | `Difficulty` = `easy` / `normal` / `hard` (`shared::protocol::Difficulty`, snake_case JSON), one value setting chess and duel together (D4, D5, D8). |
| D4 (Q4) | **Chess search**: our own on `cozy-chess` (ADR-0005): negamax alpha-beta with iterative deepening and a quiescence-free leaf; eval = material (P 100, N 320, B 330, R 500, Q 900) + piece-square tables, from the side to move. Runs in `tokio::task::spawn_blocking`. `choose(game, level, depth_limit, deadline, rng)` takes the depth and deadline explicitly (tests fix them; only C9 uses the wall clock). Mate scores are ±100 000 (minus ply, so the shortest mate wins); the noise is added to non-mate root scores only; checkmate and stalemate are detected at every node, leaf included. Easy hanging pieces (depth 1, captures assumed certain, noise) is intended. **Readable pace**: every chess move waits at least a random 400–900 ms after the state that asked for it (on the bot's clock, like thinking), so the board stays readable and Easy does not answer instantly. Per level: Easy depth 1, eval noise uniform ±150 cp per root move, cap 0.3 s; Normal depth 3, noise ±30 cp, cap 1 s; Hard depth 5, no noise, cap 3 s. The think budget = min(cap, remaining / 30 + increment), floored at 50 ms; deepening stops when the budget runs out and the last completed depth's best move is played (depth 1 always completes). |
| D5 (Q5) | **Duel odds** `p` (the attacker wins). Base: `0.5 + 0.1 × (tier(attacker) − tier(defender))`, tiers from `shared::weapons::stats(weapon_for(piece)).tier`, clamped to [0.15, 0.85]. Hard adds the match's duels so far as a per-match opponent skill: a Beta(2, 2) prior on "the bot wins its duels" updated by each duel the bot fought (won / lost); the base `p` is shifted by `(mean − 0.5)` (as attacker; as defender the shift is subtracted from `p`), clamped again. A capture is a chance node: `p · eval(capture played) + (1 − p) · eval(failed capture)`; both children are searched with the full window (−∞, +∞), and the node's value then takes part in its parent's alpha-beta as any score. A failed capture in the search reuses the rules' own `failed_capture` through a new `pub(crate) fn failed_capture_board(&cc::Board, cc::Move) -> Option<cc::Board>` in `server/src/rules/mod.rs`, which `failed_capture` itself is refactored to use (one copy of the rules): `Some(board)` for the position after it (attacker gone, defender stays, castling rights updated, other side to move), `None` when the capturer loses the game (its king lost the duel, `KingLostDuel`, or its king is left attacked, the exposed king the opponent then takes): that branch scores −mate. En passant and promoting captures are ordinary captures (the pawn's tier). Easy and Normal use `p = 1` (captures are certain), so they trade naively. Taking an exposed king, when the server offers only that, is always played without search. |
| D6 (Q6) | Nav grid, made when a duel starts from the duel's `Arena` (in `PhaseView::Duel`): 0.5 m cells over the boxes' x/z extent; a cell is blocked if its square grown by `arena::BODY_HALF` (0.4) meets a box with `min.y < arena::BODY_HEIGHT` (1.8) and `max.y > movement::STEP_UP` (0.35) (floor-level walls and cover); ramp cells are walkable; box tops are not used. A* with 8-neighbour moves (no corner cutting). A cover cell for an enemy position is a walkable cell whose eye-to-enemy-chest ray is blocked (D7's test). |
| D7 (Q7) | **Perception**: the bot sees the enemy only when the ray from its eye (feet + 1.7 m) to the enemy's chest (feet + 1.2 m) and to their head (feet + 1.6 m) is clear of arena boxes and ramps for at least one of the two (the server's `obstacle_distance`, made `pub(crate)`). Unseen, it uses the last seen position; a shot event whose `shooter` is the enemy's id updates that position to the shot's origin minus `EYE_HEIGHT` (1.7 m, `duel/combat.rs`) (heard); its own shots are ignored. It never reads anything else (the enemy's ammo, reload and trait state are already hidden in snapshots). |
| D8 (Q8) | **Duel behaviour** (starting values, tuned with D12). Easy: reaction 450 ms, aim error 9° → 4°, turn 180°/s, no flank, no reload in cover, never the trait. Normal: 300 ms, 6° → 2°, 360°/s, flanks and reloads in cover, uses only the travel traits (rook sprint while seeking far, pawn charge to close in, knight double jump on a strafe change). Hard: 180 ms, 4° → 0.8°, 720°/s, everything Normal does plus the tactical traits (queen dash, bishop diagonal dash and king blink away from the enemy into cover below 35 % health; pawn charge to close in). Aim error is an angular offset that settles from start to end over 1 s of continuous sight, grows back toward start with the target's angular speed, and is reset to start when sight is lost. The bot fires when its aim is within 1.5° of the target point and its magazine is not empty. **Preferred range** per weapon: pistol 12 m, shotgun 5 m, SMG 9 m, assault rifle 16 m, heavy 14 m. |
| D8b | **Duel decisions**, re-chosen every 12 ticks (200 ms): **Engage** (sees the enemy): strafe sideways, switching side every 0.5–1.2 s (Easy every 1.5–2.5 s), and move toward / away to keep the preferred range ±2 m. **Seek** (does not see): path to the last known position, or to the enemy's spawn if none. **Flank** (Normal/Hard, unseen for 2 s): path to the nearest walkable cell with sight of the last known position at least 4 m sideways of the straight line from it. **Cover** (Normal/Hard, health < 35 % or magazine empty while seen): path to the nearest cover cell within 8 m, reload there (Normal/Hard reload in cover also when the magazine is below 30 % and the enemy is unseen); Easy reloads where it stands when empty. During the **Duel countdown** it only aims (inputs move nothing). |
| D9 (Q9) | **Entry**: the Ready card gets a **Play vs bot** button and Easy / Normal / Hard chips (default Normal, saved with the settings), using the selected time control. New `ClientMessage::PlayBot { name, token, time_control, difficulty }` → `welcome`, then the normal `match_started` with a new optional `opponent_bot: Difficulty` (omitted for a human opponent; mirrored in `client/src/net/protocol.ts`). Side by coin, as the queue. The client names the opponent from the catalogue (en `Bot (Easy)`, pt-BR `Bot (Fácil)`; the words Easy/Normal/Hard → Fácil/Normal/Difícil) instead of `opponent_name`. The bot's `Seat.name` is `Bot`. Guests and accounts alike (the human is identified as for `join`). An unknown name or failed token answers like `join` (`auth_failed`). |
| D9b | The human's rejoin token is registered with the matchmaker (rejoin works as in any match, ADR-0006); the bot's token is random and not registered. The game over screen against a bot shows both buttons as usual: **Rematch** (the bot accepts it; sides swap, same difficulty, through the normal rematch coordinator) and **Play again**, which starts a *new* bot match at the same difficulty and time control (fresh coin and tokens), not the queue. The server keeps nothing for it: the client remembers how the match was started (`clientFlow` `start: "bot"` and the difficulty) and sends `play_bot` instead of `join`; the session accepts `PlayBot` wherever it accepts `Join` (from Idle, and as the pending message after leaving the game over screen); elsewhere (queued, in a match, practising) it is ignored like `Join`. |
| D10 (Q10) | **Etiquette**: the bot never offers a draw, never resigns, declines every draw offer (`DeclineDraw` on a `MatchState` showing the human's offer), accepts a rematch at once when offered (`AcceptRematch` on `RematchOffered` by the other side) and never offers one itself. The human's away budget, rejoin and resign work as usual; the bot is never away. The bot task stops when its event channel closes or when the pairing closes (`RematchClosed`, or `MatchEnded` without a rematch window). |
| D11 (Q11) | `PlayBot` bypasses the queue: the matchmaker's new `start_bot_match(session_id, who, tc, difficulty, tx)` builds both seats and spawns the match directly (same coin, same rejoin registry), so a bot never pairs with a queued human and a queued human never meets a bot. |
| D12 (Q12) | **Tuning harness**: `bot::sim::duel(arena, [attacker piece, difficulty], [defender piece, difficulty], seed) -> DuelWinner` runs a real `Duel` (new `pub(crate) Duel::start_seeded`, using the existing `Combat::with_seed`; a fake clock: a base `Instant` plus one tick per step, no wall clock) and each side's `DuelBrain` seeded from the sim seed with a `DuelBrain` on each side fed the snapshot each side would get (`visible_to`). CI: on Crucible, Crossroads and Split, rook vs rook, 8 seeds each with Hard attacking and 8 with Easy attacking (48 duels): Hard wins ≥ 65 %. If tuning cannot reach it, the threshold is lowered to the best reached (≥ 55 %) and the change is noted under As built. An `#[ignore]` test prints the win-rate table for every level pairing per arena. |
| D14 | The board mirror is the bot's own `rules::ChessGame` replaying the match: on each chess-phase `MatchState` whose board or side to move differs from the mirror's, it plays `last_move` with the winner of the `DuelEnded` received since the last state when `check_move` says it is a capture (a king capture needs none). If the mirror's board then differs from the state's (it should not), the bot rebuilds it from the state's board and side, without castling or en passant rights (`ChessGame::from_board`, new `pub(crate)`), and logs a warning. The search starts from the mirror's engine board (`pub(crate) fn engine_board(&self) -> Option<&cc::Board>`, `None` in an exposed-king or finished position); when the state's legal moves are all king captures (exposed king) the bot plays the first without searching (C6). |
| D13 | Input frames: one `Input` per received `Snapshot`; `seq` counts up from 1 for the bot's whole life (across duels and rematches, so it stays above the duel's `ack`); `view_tick` = the snapshot's tick; `reload` and `jump` are press frames (one frame, then false at least one frame). Move axes come from the wanted world direction rotated into the bot's yaw. |

## Expected behaviours (tests)

Chess (`server/src/game/bot/chess.rs`, pure, seeded):
- C1 Mate in one (`6k1/5ppp/8/8/8/8/8/R5K1 w`): every level plays `a1a8`.
- C2 Normal takes a hanging queen with a pawn (`4k3/8/8/3q4/4P3/8/8/4K3 w - - 0 1`): plays `e4d5`.
- C3 Duel odds change the choice (`7k/8/8/3p4/8/8/8/K2Q4 w - - 0 1`, a lone pawn the queen can take): Normal (p = 1) plays `d1d5`; Hard (p = 0.8: 0.8·100 − 0.2·900 = −100 against a quiet move) does not.
- C4 `duel_odds`: pawn vs queen → 0.2; queen vs pawn → 0.8; rook vs rook → 0.5; knight vs bishop (both tier 2) → 0.5; Hard after the bot won 3 of 3 duels: rook vs rook as attacker → 0.5 + (5/7 − 0.5) ≈ 0.714; as defender of the same → ≈ 0.286.
- C5 A failed capture that exposes the bot's king is a loss (`4r2k/8/8/8/4R3/8/8/4K3 w - - 0 1`: the rook on e4 is pinned and may only take along the file): Normal plays `e4e8`; Hard (p = 0.5, failing exposes the king) does not.
- C5b A king that loses its duel loses the game (`4k3/8/8/8/8/8/4p3/4K3 w - - 0 1`): Normal plays `e1e2`; Hard (p = 0.7, failing = `KingLostDuel`) does not.
- C5c `failed_capture_board`: from `4k3/8/8/8/8/8/7p/R3K2R w KQ - 0 1` the rook h1 failing `h1h2` → a board where White keeps long castling only; from C5b's FEN the king failing `e1e2` → `None`; from C5's FEN the pinned rook failing `e4e8` → `None`. For each, `ChessGame::play(mv, Some(Defender))` agrees (same board, or a result / exposed king for `None`).
- C6 Exposed king: when the given legal moves are all king captures, the bot plays one without searching.
- C7 Easy is noisy, Hard is not: from the start position at a fixed depth 2 and no deadline, over 20 seeds Easy's noise gives ≥ 3 distinct first moves; Hard's (no noise) gives one.
- C8 `think_budget`: Hard, 10 s left, +0 → 333 ms; Hard, 600 s, +5 s → 3 s (cap); Easy, 1 s, +0 → 50 ms (floor); Normal, 60 s, +2 s → 1 s.
- C9 The search respects the budget: Hard with a 50 ms budget returns a legal move within 200 ms.

Board mirror (`bot::chess::Mirror`):
- C10 Fed `MatchState`s and `DuelEnded`s built from a reference `ChessGame` driven with chosen `DuelWinner`s (the same fields a `Match` sends) for a game with castling, an en passant capture and a failed rook capture from its home square, the mirror's board equals each state's `board`, and on the bot's turn the mirror's `legal_moves()` equals the state's `legal_moves` (castling no longer offered after the failed rook capture).

Duel brain (`server/src/game/bot/duel/`, pure):
- B1 Nav grid on Crucible: both spawns walkable; a cell inside a wall box blocked; A* from White's spawn to Black's finds a path whose every cell is walkable and whose steps are 8-neighbours without corner cutting.
- B2 Sight: two positions with a wall box between them → not seen; with clear air → seen; a ramp between them blocks when it covers both rays.
- B3 Heard: an unseen enemy's shot event moves the last known position to the shot's origin (feet level).
- B4 Reaction: an enemy appearing in clear sight makes the bot fire no earlier than its reaction time (Easy ≥ 27 ticks, Hard ≥ 10 ticks) and Hard fires within 1 s against a still target 10 m away.
- B5 Turn speed: from facing away (180°), Easy's yaw changes at most 3° per tick (180°/s at 60 Hz).
- B6 Countdown: snapshots during the countdown produce inputs with `move_x = move_z = 0`, `fire = false`.
- B7 Reload: own magazine 0 → a reload press within 12 ticks; Normal with magazine 20 % and enemy unseen → reload press; Easy with 20 % unseen → none.
- B8 Cover: on Crucible, Normal at 30 % health at White's spawn seeing the enemy at the arena centre → its next path ends in a cover cell within 8 m of it.
- B9 Trait: Easy never sets `ability`; Hard queen at 30 % health in sight sets `ability` within 12 ticks (cooldown ready).
- B10 Input frames: `seq` strictly increases across two duels; `reload` / `jump` never true on two frames in a row.

Bot task (`server/src/game/bot/mod.rs`, with a real `Match`, paused time, as `game/tests.rs`):
- T1 Human white plays `e2e4`; the bot (black) proposes a legal move before its clock runs out.
- T2 Bot white: it moves first without being asked.
- T3 A capture by the human starts a duel; the bot sends `Input` commands during it (the human seat sees the bot's entity move or turn).
- T4 The human offers a draw: the bot declines (the human sees `draw_offer` cleared, the match goes on).
- T5 After game over the human offers a rematch: the bot accepts; a new match starts with sides swapped, and its `MatchStarted` still carries `opponent_bot`.
- T6 The bot task stops after the pairing closes (main menu / `leave_rematch`): its `JoinHandle` completes.
- T7 The human's `MatchStarted` carries `opponent_bot: Some(level)`; in a queued match it is `None` (JSON omits it).

Gateway (`server/src/gateway`):
- G1 `play_bot` with a valid name → `welcome`, then `match_started` with `opponent_bot`; nobody queued is involved (a player queued with the same time control stays queued).
- G2 `play_bot` with a bad token → `auth_failed`.
- G3 A bot match with an account writes nothing to PostgreSQL, nor does its rematch (`pg_` test: no `matches` row, progress unchanged).
- G5 `play_bot` as Play again: from the game over screen of a bot match the session leaves the pairing and starts a new bot match (a new `match_started`); while queued, `play_bot` is ignored.
- G4 The human can rejoin a bot match with their token, and the rejoin's `match_started` still carries `opponent_bot` (both `MatchStarted` sites in `game/mod.rs`, `announce` and `rejoin`).

Harness: S1 (D12) Hard beats Easy ≥ 65 % over the 48 CI duels.

Protocol: P1 `play_bot` JSON round-trips (`{"type":"play_bot","name":"neo","time_control":"3+2","difficulty":"hard"}`, time control in the same JSON form `join` uses); `match_started` with and without `opponent_bot` (also in the golden `match_started` shape test); client mirror tests the same JSON.

Client:
- U1 `clientFlow`: "playBot" from the menu sends `play_bot` with the name or token, the selected time control and difficulty; the stage goes queued → match as for `join`.
- U2 "playAgain" after a bot match sends `play_bot` again with the same difficulty; after a queued match it queues.
- U3 The opponent label: `opponent_bot: "easy"` → `Bot (Easy)` in en, `Bot (Fácil)` in pt-BR; `"hard"` → `Bot (Hard)` / `Bot (Difícil)`; none → `opponent_name`. New keys: `bot.name(level)`, `bot.difficulty.{easy,normal,hard}`, static `playBot`, `botDifficulty`.
- U4 The difficulty setting is saved and restored (default `normal`; junk → `normal`).
- U5 Every new `index.html` key exists in `en.static` (existing L2 test) and in pt-BR (parity).

## Edge cases and errors

- The bot's search panics or its blocking task fails: the bot plays the first legal move (logged), never stalls.
- A `MatchState` arrives while the bot is thinking (e.g. the human resigned, a draw was offered): a stale search's move is dropped if the state's side to move or move count changed; draw offers are declined at once.
- `MoveRejected` for the bot's move (state drifted): the bot re-reads the next `MatchState` and searches again; after 3 rejections in a row it plays the first of the state's legal moves.
- Promotion: the search picks the promotion piece (queen first in move order); captures by a promoting pawn use the pawn's tier (it promotes only if it wins, rules `MoveKind::Capture`).
- The human disconnects mid-duel: the duel pauses (server rules); snapshots stop, the bot sends nothing.
- A full event queue drops snapshots: the bot sends no input for them (ADR-0015).
- The human away: the chess clock runs and the away budget applies as in any match, so a bot match can end by the human's clock or forfeit; intended.
- The bot is never "away": its channel is drained continuously; its `tx` capacity equals a session's `EVENT_BUFFER`.
- Nav grid has no path (target cell blocked, e.g. a last known position on a box top): A* targets the nearest walkable cell to it.

## Affected files and interfaces

- `shared/src/protocol.rs` ↔ `client/src/net/protocol.ts`: `Difficulty`; `ClientMessage::PlayBot`; `MatchStarted.opponent_bot` (`#[serde(default, skip_serializing_if = "Option::is_none")]`).
- `server/src/game/mod.rs`: `Seat::bot`, filled into the opponent's `MatchStarted`. `server/src/game/duel/combat.rs`: `obstacle_distance` → `pub(crate)`; `Duel::start_seeded` (`#[cfg(test)]` or `pub(crate)`) for the harness.
- New `server/src/game/bot/`: `mod.rs` (the task: `spawn(difficulty, seed) -> (Seat, ...)`), `chess.rs` (`Mirror`, `choose`, `duel_odds`, `think_budget`), `duel/` (`nav.rs`, `sight.rs`, `aim.rs`, `brain.rs` with `DuelBrain::new(&PhaseView::Duel, NetId, Difficulty, seed)` / `on_snapshot(...) -> InputFrame`), `sim.rs` (D12), `difficulty.rs` (the per-level table).
- `server/src/services/matchmaking.rs`: `start_bot_match`. `server/src/gateway/session.rs`: `PlayBot` from Idle and Play-again.
- Client: `client/src/game/clientFlow.ts` (`playBot` event, `start: "bot"`, Play again), `client/src/game/settings.ts` (`botDifficulty`), `client/src/ui/menu.ts` + `index.html` (button, chips), `client/src/i18n/en.ts` / `ptBR.ts` (`bot.name`, `bot.difficulty`, static keys), `client/src/main.ts` (opponent label), `client/src/game/clientMatch.ts` if it holds the opponent name.
- Docs: `docs/game-design.md` (a "Playing a bot" section), `GLOSSARY.md` (done), ADR-0015 (done), `CLAUDE.md` = `AGENTS.md`.

## Slices

1. Protocol: `Difficulty`, `PlayBot`, `opponent_bot` both sides (P1); `Seat::bot` → `MatchStarted`, carried by rematch (T7).
2. Bot task skeleton (the `select!` loop) playing the first legal move, neutral inputs in duels; etiquette (T1, T2, T4–T6).
3. `start_bot_match` and the gateway, incl. Play again (G1–G5).
4. Client: settings, Ready card, flow, label, translations (U1–U5): playable end to end from here.
5. Chess I: the mirror (C10).
5b. Chess II: search, eval, budget, noise, pace (C1, C2, C6–C9).
6. Duel odds and chance nodes, `failed_capture_board` (C3–C5c).
7. Duel brain I: sight and hearing, input frames, countdown (B2, B3, B6, B10).
8. Duel brain II: aim (reaction, turn speed, error), firing, reload (B4, B5, B7, T3).
9. Duel brain III: nav grid and A* (B1).
9b. Duel brain IV: decisions (engage / seek / flank / cover), traits (B8, B9).
10. Harness and tuning (S1, the ignored table; S1's threshold is met only after tuning in this slice, and the slice may land with the ≥ 55 % fallback of D12).
11. Docs.

## As built

- C2, C3, C5, C5b: the "takes it" baseline is the same search with certain captures at depth 1 and no noise, not
  Normal: Normal's depth 3 and noise legitimately prefer a quiet move that wins the same material later (Qd4 blockading
  the pawn, Kd2 still winning e2), so it does not isolate what the odds change. The Hard-with-odds side is as planned.
- D4 pace: the 400–900 ms wait is capped at a twentieth of the bot's clock, so it never flags in a bullet game.
- D6: a cell is blocked when a body standing on its *centre* meets a box (a whole grown cell needed 1.3 m gaps and
  the right alignment; Monolith's spawn exits are 1.38 m). The grid is 2.5D: each cell stands on the floor, a box top
  up to 1.2 m, or a ramp's surface; a path steps up at most `STEP_UP` and may drop any height (Monolith's spawns
  connect only over its platforms).
- D8: it fires when its aim is within 1.5° of its *aim point* (the target plus its error), so the error shows as
  misses rather than as never firing.
- D8b: hurt, it takes cover once per duel (there is no healing, so hiding again would only run the clock out); an
  empty magazine sends it to cover every time. With no cover in reach it backs away.
- D8: the knight's second jump is the jump key in the air (that is how the trait works), so a knight bot never sets
  the trait key.
- D9: the difficulty is kept by the client flow like the time control (`localStorage` `fps-chess-bot-difficulty`),
  not in `settings.ts`; static keys `botLevel`, `playBot`, the chips from `bot.difficulty`.
- G5: `play_bot` while queued or in a match answers "already joined", exactly as `join` does.
- S1: Hard won all 48 CI duels against Easy; no tuning was needed. The ignored table (20 seeds a pairing) shows equal
  levels near 50 % and each level well above the one below on every pool arena.
- Edge cases, `MoveRejected`: the match sends no new state after a refusal, so the bot searches the same position
  again (with its pace, never at once) for the first two rejections in a row, plays the first legal move on the third,
  then waits for a new state. A stopped search (a new position, a reset) also sets a cancel flag that the blocking
  search polls next to its deadline, so it frees its thread at once. Not tested: a panicking search (no seam to inject
  one); the code falls back to the first legal move.
- D10 stopping: the task stops on `RematchClosed`, on `Replaced`, or when its event channel closes. A match that ends
  with no rematch window stops its task and so drops the bot's seat, which closes that channel; there is no separate
  `MatchEnded` rule.
