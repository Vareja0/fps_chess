# Reconnect to a running match (#15)

Glossary: **Away** (widened), **Away budget** (new), **Rejoin** (widened), **Forfeit**, **Grace period**,
**Time limit**, **Client stage**. ADRs: ADR-0006 (rejoin by per-match token; amended here: the whole match,
not duel-only), ADR-0001 (server authoritative). Design: `docs/game-design.md` § Disconnects.

## Goal

A player whose connection drops keeps their seat for the whole match, in either phase, and can rejoin
with their per-match token. Each player may be away for 60 s in total per match; past that they forfeit.
The chess clock keeps running while away; a duel pauses with its 15 s grace as today.

## Already built (#7, kept)

Per-seat rejoin token in `match_started`, `sessionStorage` on the client; a rejoin during a duel (away or
still seated, D19 takeover); the duel's 15 s grace per duelist per duel; both away at a grace expiry → the
match ends with no result (`Due::Deserted`); the client's rejoining stage with a retry every 1 s.

## Out of scope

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
- **D5 Both away at a budget expiry**: the match ends with no result (as `Due::Deserted`).
  If both budgets run out at the same instant, also no result.
- **D6 Rejoin in any phase**: a token is accepted for the whole match (until it ends). A rejoin onto a
  seated session takes it over (`Replaced`), as in a duel today. The away time is charged to the budget
  on return. ADR-0006 is amended; `docs/game-design.md` § Disconnects drops the "until #15" note.
- **D7 What forfeits at once**: a stalled session (`Failure::Full`) forfeits at once, as today. A closed
  session (`Failure::Closed`, including the gateway's `Leave` when a socket goes) is away, in any phase.
  Resign is the voluntary way out.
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
  `rejoin_rejected` or the match ending stops it sooner.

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
- **S6** A rejoin onto a still-seated chess-phase session takes it over: the old session gets `Replaced`.
- **S7** White is away; black captures → the duel starts with white away: black's duel state has
  `waiting_for = white`; after 15 s white loses the duel (as `Due::Abandoned`), the match goes back to the
  chess phase and does **not** end; black gets the chess state with `opponent_away_ms` = 45 000.
- **S8** A duelist away in a duel for its whole grace loses the duel, and the match continues (replaces
  today's "grace expiry then forfeit" expectation); with its budget left it can still rejoin in the
  chess phase.
- **S9** Budget across phases: white away 10 s in a duel (rejoins), then leaves in the chess phase →
  black wins 50 s later.
- **S10** Both away in the chess phase → when the first budget runs out the match stops with no
  `match_ended` sent and no result.
- **S11** A rejoin with an unknown token is rejected (kept); a rejoin with a valid token in the chess
  phase is now accepted (the old "outside a duel is rejected" test changes).
- **S12** A stalled seat (send buffer full) still forfeits at once (existing test kept).

Wire (`shared/src/protocol.rs`, `client/src/net/protocol.ts` tests):

- **W1** `match_state` serialises `opponent_away_ms` (null and a number); JSON without it parses as null.

Client:

- **C1** `clientFlow`: a socket closing in the chess phase (`inMatch`, not in a duel) → stage `rejoining`
  (was: game over "Connection lost — match lost"); the same in the splash.
- **C2** `clientFlow`: the rejoin gives up after 60 s (a timer at 59 s still retries, at 60 s it fails).
- **C3** `ClientMatch.view` in the chess phase with `opponent_away_ms = 45 000`, 2.2 s after the state
  arrived → status `Opponent disconnected — forfeits in 43 s`; null → no such line (status null as today).

## Edge cases

- The away player's own turn and their flag falls while away: `timeout`, checked before the budget (D2).
- Away in the chess phase, then the opponent offers a draw: the offer stands; the away player sees it on
  return (the state carries `draw_offer`).
- Budget left smaller than the duel's grace (e.g. 5 s left, grace 15 s): the budget expires first →
  forfeit during the duel (the match ends `opponent_left`).
- A rejoin after the budget expired: the match has ended → the token is gone → `rejoin_rejected` (kept).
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
- Docs: `docs/game-design.md` § Disconnects, ADR-0006 amendment, `GLOSSARY.md` (done), `CLAUDE.md` /
  `AGENTS.md` summary line (15 s grace → plus 60 s away budget, rejoin in any phase).

## Slices

1. Wire field `opponent_away_ms` on both sides (W1), always null.
2. Server: a closed session in the chess phase is away; budget expiry forfeits (S1, S2, S4, S12).
3. Server: rejoin in the chess phase, budget charged (S5, S6, S11).
4. Server: duels and the budget — away at duel start, grace expiry no longer forfeits, budget across
   phases, budget expiring inside a duel (S7, S8, S9).
5. Server: both away (S10), flag while away (S3).
6. Client: flow rejoins in the chess phase, 60 s window (C1, C2); status line (C3).
7. Docs: game-design, ADR-0006, CLAUDE.md/AGENTS.md.
