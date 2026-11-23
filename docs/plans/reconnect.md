# Reconnect to a running match (#15)

(The issue's title says "reconnect"; the domain term is **Rejoin**. `REJOIN_WINDOW_MS` is the client-side
limit on rejoin attempts, not a domain term.)

Glossary: **Away** (widened), **Away budget** (new), **Rejoin** (widened), **Forfeit**, **Grace period**,
**Time limit**, **Client stage**. ADRs: ADR-0006 (rejoin by per-match token; amended here: the whole match,
not duel-only), ADR-0001 (server authoritative). Design: `docs/game-design.md` § Disconnects.

## Goal

A player whose connection drops keeps their seat for the whole match, in either phase, and can rejoin
with their per-match token. Each player may be away for 60 s in total per match; past that they forfeit.
The chess clock keeps running while away; a duel pauses with its 15 s grace as today.

## Already built (#7, kept)

Per-seat rejoin token in `match_started`, `sessionStorage` on the client; a rejoin during a duel (away or
still seated, D19 takeover); the duel's 15 s grace per duelist per duel; the client's rejoining stage with
a retry every 1 s. (`Due::Deserted`, both away at a grace expiry → no result, is removed: D4b.)

The rule being built is `docs/game-design.md` § Disconnects: "Any disconnect longer than 60 s in total
forfeits the game" and "During the chess phase the disconnected player's clock keeps running".

## Out of scope

- Abuse: abandoning a match (away up to 60 s) and queueing another meanwhile; an away seat losing every
  capture duel only after the present player waits out its 15 s grace. Both possible; not handled here.

- Account-based rejoin (another tab, another device without the token).
- A stalled session (its send buffer full) stays an immediate forfeit (D7).
- A session already gone when the match is announced (it never got its token) stays an immediate forfeit.
- Skipping the match-found splash on a rejoin (the splash stands as today).

## Decisions

- **D1 Away budget**: each player has 60 s (`AWAY_BUDGET`) of away time per match, used up across every
  disconnect, chess phase and duels alike. A duel's away time uses both the duel's 15 s grace and the
  budget. When a player's budget runs out (`away_since + remaining budget`), they forfeit:
  `opponent_left` for the other side, whatever the phase.
- **D2 Chess phase while away**: the seat stays; the match runs on. The away player's clock keeps
  running when it is their turn (they may flag first: `timeout`). The opponent may move when it is their
  turn. A draw offer stays open either way; the away player cannot answer it. An away player gets no
  messages (as an away duelist today).
- **D3 Duel against an away player**: a capture by the present player starts the duel as usual, with the
  away side marked away in it at once (paused; their grace runs from the duel's start). They lose the duel
  if they do not return within the grace, as today.
- **D4 Grace expiry no longer forfeits**: the duelist loses the duel only; the match goes on in the chess
  phase with them still away on what is left of their budget (`Due::Abandoned` stops removing the seat).
- **D4b Grace expiry with both away** (user decision): the same as D4: the side whose grace ran out loses
  the duel, the match returns to the chess phase with both still away on their budgets. `Due::Deserted` is
  removed from the duel; only D5 ends a match with no result. Both graces expiring at the same instant: the
  first seat in the duel's seat order whose grace expired loses (deterministic; `Duel::due` keeps its
  `find_map` order).
- **D5 Both away at a budget expiry** (user decision, confirmed): when a player's budget runs out while
  the other player is also away, the match ends with no result and nothing is recorded, even if the other
  still has budget left. Both budgets running out at the same instant: also no result.
- **D5b One owner of "away"**: `Client.away_since: Option<Instant>` (with `away_used: Duration`) on the
  match is the single source of "is away": it gates every send (`broadcast_state`, snapshots, `DuelEnded`,
  `MoveRejected`) and `Match::away()` reads it, in both phases. It is set by a closed session (D7) and
  cleared only by a rejoin (D6), which adds `now − away_since` to `away_used`. The duel's own seat state
  (`away_since`, `grace_left`) is driven from it: `duel.away(side)` when a seat goes away during a duel or
  a duel starts with it away (D3), `duel.back(side)` on its rejoin.
- **D5c Timing**: a budget expires at `away_since + (AWAY_BUDGET − away_used)`, due when `now >=` that
  instant (as the grace, `>=`). The budget runs during everything while away, a duel's countdown and a
  paused time limit included. The run loop wakes at the minimum of the flag, the duel's deadline and the
  earliest budget expiry. `before` checks, in order: the flag, then budget expiry, then the duel's due.
- **D6 Rejoin in any phase**: a token is accepted for the whole match (until it ends). A rejoin onto a
  seated session takes it over (`Replaced`), as in a duel today. The away time is charged to the budget
  on return. ADR-0006 is amended; `docs/game-design.md` § Disconnects drops the "until #15" note.
- **D7 What forfeits at once**: a stalled session (`Failure::Full`) forfeits at once, as today, and so
  does a session already closed when the match is announced (`announce`: it never got its token). A
  closed session later (`Failure::Closed`, including the gateway's `Leave` when a socket goes) is away, in
  any phase. Resign is the voluntary way out. Commands (`Leave`, `Resign`, draw answers, inputs) from a
  session that was replaced by a rejoin are ignored (`side_of` no longer finds it).
- **D8 Wire**: `match_state` gains `opponent_away_ms: Option<u64>`: the opponent's budget left in ms if
  they are away, else null (serde default, so older JSON still parses). Per recipient: the recipient is
  never away (away seats get no state), so only the opponent's absence is ever shown; this carries the
  same information as the "list of away sides" agreed in the interview, without an entry that can never
  be the recipient. Mirrored in `client/src/net/protocol.ts` (ADR-0002). In the chess phase the client's
  status line reads `Opponent disconnected — forfeits in N s` (N = ceil of seconds left, counted down
  locally from the state's arrival, like the duel's grace); the duel keeps its own waiting display.
  A state is broadcast when a player goes away and when they return, so the line appears and clears.
- **D9 Client rejoin window**: a socket closing in the splash or in the match (either phase) goes to the
  Rejoining stage. `REJOIN_WINDOW_MS` becomes 60 000 (the budget); the retry stays every 1 s; a
  `rejoin_rejected` or the match ending stops it sooner. Accepted: the window is per drop, while the
  server's budget is cumulative, so on a second drop the client may keep trying after the server has
  forfeited it; the server's answer (`rejoin_rejected`, the token gone) ends the stage.
- **D5d Driving the duel from the match** (slice 2a): `Match::away()`, `broadcast_state`, `state_for`, the
  snapshot loop and `end_duel`'s `DuelEnded` gate all read `Client.away_since`, not `duel.is_away`.
  `duel.away(side, now)` is called with the current instant (on going away during a duel, and at a duel's
  start for a seat already away: its grace runs from the duel's start, D3), while the budget maths (D5c)
  always uses `Client.away_since`. `Match::rejoin` decides takeover (`Replaced`) vs return from the Client
  flag: no `Replaced` to an away seat (its channel is closed). The old `Due::Abandoned` handling
  (`remove(vec![side])` after `end_duel`) is deleted; the away loser keeps its seat in `clients`. Until
  slice 5, a budget expiry ends the match with a win for the opponent; slice 5 adds D5 (no result when the
  opponent is also away).
- **D11 Budget forfeit inside a duel**: the match ends at once (`opponent_left` for the present side;
  with both away, D5); the unfinished duel is discarded: no `duel_ended`, no duel record, as a resignation
  during a duel today. The forfeit builds `win_for(opponent, OpponentLeft)` itself (not through `remove`).
- **D12 Away budget in the duel phase**: `opponent_away_ms` is filled in both phases. The duel HUD's
  waiting countdown shows `min(grace left, budget left)`, so it reaches 0 when the opponent's seat is
  actually lost. The min applies only while `waiting_for` is the opponent (otherwise both are null).
- **D13 Idempotent**: a seat going away while already away is a no-op (keeps its first `away_since`), e.g.
  `Leave` plus a failed send for the same closed session.
- **D14 Same-instant order**: every command first runs `before(now)`, so a budget expiry due at the instant a
  rejoin arrives wins: the match ends and the rejoin finds no match (`rejoin_rejected`).
- **D15 Client after a chess-phase rejoin**: `match_started` while rejoining shows the splash, then the board
  view on its timer, then the chess state as usual (no wait for a duel). `socketClosed` loses its `inDuel`
  field (only that one: `main.ts`'s `inDuel` for `frameFor` stays): in the splash or the match a closed
  socket always goes to rejoining. (Implementation note: `socketClosed` also lost its `record`, now unread,
  and the `rejoined` flag, whose only other use was cancelling the rejoin timer, became a local check.
  `ClientMatch.socketClosed()` returns nothing and marks rejoining in either phase.)
  The gateway (`session.rs`) needs no change: `Rejoin` from `Idle` is already phase-blind.
  A failed rejoin keeps `rejoinFailedText()` ("Could not rejoin the match"), neutral about the result.
- **D10 Rounding**: `opponent_away_ms` is the budget left in whole ms, rounded down (`as_millis`).

## Expected behaviours (tests)

Server (`server/src/game/tests.rs`, paused time; "leaves" = `MatchCommand::Leave`, i.e. a closed session):

- **S1** Chess phase, white leaves → no `match_ended`; black gets a `match_state` with
  `opponent_away_ms = 60 000`; the match is still running.
- **S2** Chess phase, white leaves and does not return → after 60 s black gets `match_ended` (black wins,
  `opponent_left`), not before (59.9 s: nothing ended).
- **S3** White leaves at its own turn → its clock keeps running. A 1+0 match: white thinks 30 s, leaves
  (30 s left on its clock, 60 s of budget) → black wins by `timeout` 30 s later, not `opponent_left`.
- **S4** White leaves, black (to move) plays a quiet move → accepted; black gets the new state.
- **S5** White leaves in the chess phase, rejoins after 10 s with its token → it gets `Assigned`,
  `match_started` (same side, same token) and a `match_state`; black gets a state with
  `opponent_away_ms = null`. Then white leaves again and stays away → black wins after 50 s more, not 60.
- **S6** A rejoin onto a still-seated chess-phase session takes it over: the old session gets `Replaced`;
  a rejoin by an away seat sends no `Replaced`.
- **S7** White leaves at t0 (black to move, a capture available); black captures at t0 → the duel starts
  with white away: black's duel state has `waiting_for = white`; at t0 + 15 s white loses the duel, the
  match goes back to the chess phase and does **not** end; black gets `duel_ended` then the chess state
  with `opponent_away_ms = 45 000`.
- **S8** A duelist away in a duel for its whole grace loses the duel, and the match continues (replaces
  today's "grace expiry then forfeit" expectation); with its budget left it can still rejoin in the
  chess phase.
- **S9** Budget across phases: white away 10 s in a duel (rejoins), then leaves in the chess phase →
  black wins 50 s later.
- **S10** Both away in the chess phase: white leaves at t0, black at t0 + 50 s → at t0 + 60 s (white's
  budget out, black still has 50 s) the match stops with no `match_ended` sent and no result.
- **S13** Both away in a duel: both leave during a duel; at the first grace expiry the expiring side loses
  the duel and the match does **not** stop; a rejoin by either side afterwards gets the chess phase.
- **S14** Budget smaller than the grace: white away 55 s in the chess phase (rejoins), then black
  captures and white leaves at the duel's start → 5 s later black gets `match_ended` (black wins,
  `opponent_left`), before the 15 s grace.
- **S15** A `Leave` from a session replaced by a rejoin is ignored (the new session stays seated, nobody
  goes away).
- **S14b** In S14, black gets no `duel_ended`, and the finished match has no duel record for that duel.
- **S16** White offers a draw and leaves; black accepts → the match ends in a draw (`draw_agreement`).
  White offers, black leaves and rejoins → black's state on return has `draw_offer = white`.
- **S17** Both leave at the same instant → at +60 s the match stops with no result.
- **S18** White leaves at t0; its rejoin arrives at exactly t0 + 60 s → the match has ended (black wins,
  `opponent_left`) and the rejoin is rejected.
- **S19** A second `Leave` for an already-away seat does not restart its budget: white leaves at t0, a
  second `Leave` with the same session id at t0 + 30 s → black still wins at t0 + 60 s.
- **S10b** After a no-result end (S10), no `match_ended` was sent to either seat and a later rejoin with
  either token is rejected.
- **S21** Both graces expiring at the same instant (both leave together in a duel): the first seat in the
  duel's seat order loses the duel (D4b tie-break).
- **S22** The duel `grace_ms` field still carries the plain grace (not the min with the budget).
- **S2a** (slice 2a, behaviour-neutral) a chess-phase `Leave` is still an immediate forfeit after the refactor
  (the existing test stays green until 2b changes it).
- **S20** Black's duel state while white is away in a duel carries `opponent_away_ms` (budget left).
- **S11** A rejoin with an unknown token is rejected (kept); a rejoin with a valid token in the chess
  phase is now accepted (the existing test `a_rejoin_with_an_unknown_token_or_outside_a_duel_is_rejected`
  in `server/src/game/tests.rs` loses its "outside a duel" half). Tests that expect today's behaviour
  change with it: `when_a_player_leaves_the_opponent_wins_and_the_match_stops` (now S2, after 60 s) and
  `when_both_duelists_are_away_the_match_stops_at_the_first_deadline` (now S13).
- **S12** A stalled seat (send buffer full) still forfeits at once, in the chess phase (existing test
  kept) and in a duel (existing behaviour, asserted).

Wire (`shared/src/protocol.rs`, `client/src/net/protocol.ts` tests):

- **W1** `match_state` serialises `opponent_away_ms` (null and a number) in the golden JSON shape test
  next to the existing `match_state` shape test; JSON without it parses as null.

Client:

- **C1** `clientFlow`: a socket closing in the chess phase (`inMatch`, not in a duel) → stage `rejoining`
  (was: game over "Connection lost — match lost"); the same in the splash.
- **C2** `clientFlow`: the rejoin gives up after 60 s (a timer at 59 s still retries, at 60 s it fails);
  a `rejoin_rejected` before then ends it at once (kept).
- **C4** `clientFlow`: rejoining, `match_started` arrives → splash; its timer → in match (board view);
  no duel is awaited. A fresh `ClientMatch` fed the chess-phase `match_state` after a rejoin shows the full
  board, clocks, `draw_offer` and legal moves (as for any match start).
- **C5** The duel HUD's waiting countdown with `grace_ms = 15 000` and `opponent_away_ms = 5 000` shows
  5 s (D12).
- **C3** (the string in `ui/text.ts`, tested there too) `ClientMatch.view` in the chess phase with `opponent_away_ms = 45 000`, 2.2 s after the state
  arrived → status `Opponent disconnected — forfeits in 43 s`; null → no such line (status null as today).

## Edge cases

- The away player's own turn and their flag falls while away: `timeout`, checked before the budget (D2).
- Away in the chess phase, then the opponent offers a draw: the offer stands; the away player sees it on
  return (the state carries `draw_offer`).
- Budget left smaller than the duel's grace (e.g. 5 s left, grace 15 s): the budget expires first →
  forfeit during the duel (the match ends `opponent_left`).
- A rejoin after the budget expired: the match has ended → the token is gone → `rejoin_rejected` (kept).
- A draw offer from a player who then goes away stands; the opponent may accept it (the match ends in a
  draw) or decline it.
- Away at the start of the duel's countdown: the duel starts paused (D3); on return the countdown runs in
  full (existing rule).

## Affected files and interfaces

- `server/src/game/mod.rs`: `Client` gains `away_since: Option<Instant>` and `away_used: Duration`;
  `seats_failed` makes a closed session away in any phase; `before` checks budget expiry (after the flag,
  before the duel's due); the run loop wakes at the earliest budget expiry; `start_duel` marks away sides
  away in the new duel; `Due::Abandoned` no longer removes; `rejoin` works in any phase; `state_for` fills
  `opponent_away_ms`; `AWAY_BUDGET` const.
- `shared/src/protocol.rs` ↔ `client/src/net/protocol.ts`: `opponent_away_ms`.
- `client/src/game/clientFlow.ts`: socket closed → rejoining in both phases; `REJOIN_WINDOW_MS = 60_000`.
- `client/src/game/clientMatch.ts` (+ `ui/text.ts` if the string lives there): the status line.
- Docs: `docs/game-design.md` § Disconnects (the "both away at a grace expiry → no result" sentence
  changes per D4b; the "until #15" note goes), ADR-0006 amendment (title, status line with a dated
  amendment note, the consequences, and the bearer-secret sentence widened to the whole match), `GLOSSARY.md` (done), `CLAUDE.md` /
  `AGENTS.md` summary line (15 s grace → plus 60 s away budget, rejoin in any phase).

## Slices

All slices land on one branch and merge together: between 2b and 3 a chess-phase drop is kept but cannot
yet be rejoined, which never ships. Server tests use paused time and advance to exact instants (`>=`
rules, D5c).

1. Wire field `opponent_away_ms` on both sides (W1), always null.
2a. Server refactor: `Client.away_since`/`away_used` own "away" (D5b, D5d, D13); the duel's seat state is
   driven from it; `seats_failed` sets `away_since` only in its duel branch (2b widens it to the chess
   phase); behaviour unchanged, existing duel tests green (S2a).
2b. Server: chess-phase away, `state_for` fills `opponent_away_ms` (both phases, D12), budget expiry
   forfeits with a win for the opponent, run-loop wake (S1, S2, S3, S4, S12, S19).
2c. Server: a duel started against an away seat marks it away (D3's start; S7's duel start, S20).
3. Server: rejoin in any phase, the budget charged on every rejoin, duel or chess (S5, S6, S9, S11, S15,
   S16, S18).
4. Server: duels and the budget — grace expiry no longer forfeits, both away in a duel (D4b), budget
   expiring inside a duel discards it (S7, S8, S13, S14, S14b, S21, S22).
5. Server: both away at a budget expiry, D5 (S10, S17, S10b).
6. Client: flow rejoins in either phase, `inDuel` gone, 60 s window (C1, C2, C4); status line and HUD
   countdown (C3, C5).
7. Docs: game-design (the match-level no-result case is now D5 only; the "Any disconnect longer than 60 s
   in total forfeits" rule stays as written, it now holds literally), ADR-0006 (title, status, body),
   CLAUDE.md/AGENTS.md.
