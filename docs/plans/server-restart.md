# Plan: server restart (finish running matches before a deploy's exit)

Issue: #69. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Server restart**, **Restart grace**, **No result**,
**Away**, **Rematch**, **Practice range**, **Bot**, **Invite**, **Queue**), [ADR-0006](../adr/) (a dropped player
keeps their seat and rejoins), [ADR-0015](../adr/) (bot seats), [ADR-0016](../adr/) (metrics). No ADR: the rules
are easy to change and follow from the deploy's shape.

## Goal

A deploy no longer kills running matches. On SIGTERM the server stops pairing, ends what has nothing at stake (bot
matches, practice), tells every connected player, and lets human matches finish for up to the **Restart grace**
(5 min). It exits as soon as no human match is left (and their results are written), or when the grace runs out, after
ending what is still running with **No result**.

## Out of scope

- Zero-downtime deploys (a second server taking new players during the grace). The deploy stops the old container
  before starting the new one, so during a restart nobody can start a new match.
- Recording a forced end anywhere (history, ratings). Changing how `rejoin_rejected` reads (it already says "Could
  not rejoin the match").

## Decisions

| # | Decision |
|---|---|
| D1 | **Grace**: `SHUTDOWN_GRACE_SECS`, a whole number 0–1800, default 300, parsed by `config::parse_shutdown_grace` like `parse_duel_time_limit` (absent or empty = default; anything else out of range or not a number fails startup). |
| D2 | **Signal**: the first SIGTERM or Ctrl-C starts the **Server restart** (`Shutdown::begin(grace)`); a second one exits at once. `main` then waits for whichever comes first: no human match left (`Shutdown::drained`), the grace + 5 s (time for the forced ends to send and log), or the second signal; then `main` returns and the process exits. HTTP and WebSockets keep being served until then. |
| D3 | **`Shutdown`** (`server/src/shutdown.rs`, cloned into `AppState.shutdown`, the `Matchmaker` (builder `Matchmaker::shutdown(Shutdown)`), every `Match` (carried by `into_rematch`) and practice): a `tokio::sync::watch` of `Option<tokio::time::Instant>` (the grace's end; `None` before a restart), plus a count of **holds**. `begin(grace)` sets the deadline once (a second `begin` keeps the first); `deadline()` reads it; `subscribe()` gives a receiver; `hold() -> Hold` counts one unit while alive; `drained()` resolves when the restart has begun and no `Hold` is alive. |
| D4 | **Holds**: each human match (no bot seat) holds one from its spawn; when it finishes with a result, the hold moves into the spawned task that writes the result to PostgreSQL, so `main` never exits before a finished match is recorded. A rematch coordinator holds none (D7). |
| D5 | **Refusals**: while restarting, the session answers `join`, `play_bot`, `create_invite`, `join_invite` and `start_practice` with `server_restarting` and stays where it was; `Matchmaker::join`, `start_bot_match`, `create_invite` and `join_invite` also refuse (seat dropped, nothing paired) so no race pairs anyone after `begin`. `rejoin` keeps working (a dropped player takes back their seat). |
| D6 | **Notice**: every session subscribes; when the restart begins it sends `server_restarting { ends_in_ms }` (ms to the grace's end, from the deadline). A queued session (queue or open **Invite**) also leaves the matchmaker (`Matchmaker::leave`, which closes its invite) and goes `Idle`. A session in a match stays in it. |
| D7 | **Rematch**: a pairing on the **Game over screen** when the restart begins (or reaching it during one) closes its rematch at once: `rematch_closed` to both, the coordinator returns. An `offer_rematch` during a restart therefore meets a closed pairing. |
| D8 | **Bot matches and practice** end at once when the restart begins: a bot match sends `match_aborted` to its human seat and ends with **No result** (as D9, counted, never recorded); a practice session sends `practice_ended` and ends. |
| D9 | **Forced end**: a human match still running at the grace's end sends `match_aborted` to every seat still connected, logs `match aborted by restart` with its id at `warn`, increments `fps_chess_matches_aborted_total`, and ends with **No result**: no `match_ended`, nothing written, no rating change, no rematch. A match that ends inside the grace ends as usual (recorded, rated, rematch offered and then closed by D7). |
| D10 | **Protocol**: `ServerMessage::ServerRestarting { ends_in_ms: u64 }` (`server_restarting`) and `ServerMessage::MatchAborted` (`match_aborted`, no fields), mirrored in `client/src/net/protocol.ts`. |
| D11 | **Client**: `server_restarting` → flow event `serverRestarting { endsAt }` (now + `ends_in_ms`). In a match (board or duel) the HUD shows the **restart banner** "Server restarting — finish your match (m:ss)" counting down to `endsAt`; elsewhere the menu note "Server restarting — back in a minute". While restarting, Enter arena, Play vs bot, Create private match, joining an invite and Practice show that note instead of sending; the flag clears on the next socket open (the new server). `match_aborted` → the game over screen with "No result — the server restarted" and no rematch. Strings in `en.ts` and `ptBR.ts`. |
| D12 | **Deploy**: `docker-compose.prod.yml`'s `app` gets `stop_grace_period: 330s` (grace + 30 s); the deploy's SSM `executionTimeout` becomes 900 and its poll loop 180 × 5 s. The production host's own compose file needs the same `stop_grace_period` (a one-time manual step, written in `docs/deploy.md` or the compose file's header; noted in delivery). |
| D13 | **Metrics**: counter `fps_chess_matches_aborted_total` (`Metrics::match_aborted()`), in `docs/observability.md`. |
| D14 | **Docs**: glossary terms written with this plan; CLAUDE.md = AGENTS.md one sentence. |

## Expected behaviours (tests)

Shutdown (`server/src/shutdown.rs`, `start_paused` tokio tests):
- S1: before `begin`, `deadline()` is `None` and `drained()` is pending; after `begin(5 min)` the deadline is now + 5 min; a second `begin(1 s)` keeps it.
- S2: `drained()` resolves right after `begin` with no hold; with a hold alive it stays pending until the hold drops.

Config: C1 `parse_shutdown_grace`: absent/empty → 300 s, "0" → 0, "1800" → 1800 s, "1801", "-1", "x" → error.

Match (`server/src/game/` tests, the existing match harness with a `Shutdown`):
- M1: a human match after `begin(10 s)` keeps playing (a move is accepted); a resignation inside the grace sends `match_ended` as usual.
- M2: a human match still running at the deadline: both seats get `match_aborted`, no `match_ended`, the match's handle closes, `matches_aborted` is 1, and no `FinishedMatch` is recorded (the recording test seam used by the match-history tests).
- M3: a bot match ends at `begin`: its human seat gets `match_aborted` at once.
- M4: a finished pairing in its rematch window gets `rematch_closed` when the restart begins.
- M5: the shutdown is drained only once the human match has ended (hold dropped), and not before.

Practice: P1 a practice session gets `practice_ended` when the restart begins.

Socket (`server/src/gateway/mod.rs` tests, `serve_with_shutdown`):
- W1: an idle socket receives `server_restarting` with `ends_in_ms` within (0, grace].
- W2: after `begin`, `join` is answered by `server_restarting` (no `queued`); two players who join after `begin` are never paired.
- W3: a queued player gets `server_restarting` when the restart begins; a second player joining then is refused too (the first left the queue).
- W4: a player with an open invite gets `server_restarting`; the invite's code then previews as not found.

Client (Vitest, `clientFlow.ts` and a pure banner formatter):
- F1: `serverRestarting` in a match sets the restart banner deadline; in the menu sets the note; `play` while restarting shows the note and sends nothing; the next `opened` clears it and `play` sends `join`.
- F2: `matchAborted` → game over screen with the no-result text and rematch unavailable.
- F3: `restartBannerText(endsAt, now)` → "Server restarting — finish your match (4:59)", clamps at 0:00; i18n parity covers the new keys.

## Edge cases

- `SHUTDOWN_GRACE_SECS=0`: human matches are aborted at once (deadline = now).
- A player away when the grace ends: they get nothing (their socket is gone); on reconnecting to the new server, their rejoin is rejected ("Could not rejoin the match").
- A duel in progress at the deadline is discarded with the match.
- A rematch accepted just before `begin` spawns a new human match that holds and plays on like any other.
- SIGKILL (Docker's grace exceeded, or a crash) still drops everything: unchanged behaviour.

## Files

New `server/src/shutdown.rs`; `server/src/main.rs` (signals, wait, `AppState.shutdown`), `server/src/config.rs`,
`server/src/services/matchmaking.rs`, `server/src/game/mod.rs`, `server/src/game/practice.rs`,
`server/src/gateway/session.rs`, `server/src/gateway/mod.rs` (tests), every test `AppState` literal,
`server/src/metrics.rs`, `shared/src/protocol.rs` ↔ `client/src/net/protocol.ts`, `client/src/main.ts`,
`client/src/game/clientFlow.ts`, `client/src/ui/` (HUD banner), `client/index.html`, `client/src/i18n/en.ts` +
`ptBR.ts`, `docker-compose.prod.yml`, `.github/workflows/docker.yml`, `docs/observability.md`, CLAUDE.md = AGENTS.md.

## Slices

1. `Shutdown` (S1, S2) with its first use: `AppState.shutdown` (every literal), config (C1), `main`'s signal handling and
   wait.
2. Protocol messages; session notice and refusals (W1, W2), matchmaker refusals and queue/invite leave (W3, W4).
3. Matches: holds, forced end, metric (M1, M2, M5); bot matches (M3); rematch close (M4).
4. Practice (P1).
5. Client: flow, banner, menu note, i18n (F1–F3).
6. Deploy config, docs.
