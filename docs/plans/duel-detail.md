# Plan: duel detail — record each decided duel, `GET /api/me/matches/{id}`

Issue: #39 (follow-up of #31). Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Duel record**, **Accuracy**,
**Match history**, **Duel**, **Attacker**, **Defender**, **Duelist**, **Health**, **Time limit**, **Shot**, **Hit**,
**Pull**, **Arena**, **Result**), [plan match-history](match-history.md) (D3 one transaction, D6 errors, D7
caller's point of view, D12 store seam, D16 caller from the token),
[ADR-0009](../adr/0009-accounts-password-login-redis-sessions.md). No new ADR: a table and a read endpoint are cheap
to change.

## Goal

Every duel decided in a recorded match (one with at least one **Account**) is written next to its `matches` row, in
the same transaction. A logged-in player can fetch one of their matches with its duels, told from their side.

## Out of scope

- The client: showing duels on the History screen (follow-up issue, filed at delivery).
- Duels cut short by the match ending (resignation, a leave, both gone): no record (D2).
- Damage overkill, per-pull counts, positions, replays.
- Any WebSocket/protocol change (`DuelEnded` is unchanged).
- Changing `GET /api/me/matches` (the list stays as it is).
- A Postgres-backed automated test (no Postgres in CI, as for #31); the SQL path gets a manual check. (Since #60 CI runs PostgreSQL: see `docs/plans/postgres-ci-tests.md`.)

## Decisions

| # | Decision |
|---|---|
| D1 (Q1) | **Kept per duel:** its order in the match (1 = first decided duel), the capture move (`ChessMove`: from, to, promotion), the arena name, the attacker's side and piece kind, the defender's piece kind, the winning role (`attacker`/`defender`), the end reason (`DuelEndReason`: `eliminated`, `timeout`, `abandoned`), both final healths, the fight time in ms, and for each duelist its **Shot**s fired and **Hit**s. A shotgun pull adds every pellet to shots (glossary **Shot**). The weapon tier is not stored: it follows from the piece. |
| D2 (Q2) | **Only decided duels.** A duel is recorded when `end_duel` runs (elimination, timeout, abandonment). A match that ends during a duel (resignation, opponent left; a flag cannot happen: `start_duel` stops the clocks, so `flagged` sees no running side) drops the running duel: nothing is recorded for it. The match row's reason already says how it ended. |
| D3 (Q3) | **Endpoint `GET /api/me/matches/{id}`**, `Authorization: Bearer`. 200 body: the match's history entry fields (exactly as one list entry, match-history D7) plus `duels: [duel…]` in order. Checks in this order (same as the list, match-history D6): history store or session store missing → 503 `{"error":"match history is unavailable"}`; no/unknown token → 401 `{"error":"not logged in"}`; `{id}` not a UUID, no such match, or a match the caller played neither side of → 404 `{"error":"match not found"}` (one answer for all three, so ids of other players' matches are not confirmed); a failed read → 503. The handler takes `Path<String>` and parses the UUID itself after the 503 and 401 checks, so axum's plain-text `Path` rejection never answers. |
| D4 (Q4) | **Each duel from the caller's side:** `{order, move, arena, role, won, reason, duration_ms, you, opponent}`. `role` is the caller's role (`attacker`/`defender`), `won` is `true` if the caller's role won the duel. (Not `result`: a **Result** is the match's, and the flattened entry already has a top-level `result`.) `you`/`opponent` are `{piece, health, shots, hits, damage}`: `piece` the lowercase piece kind, `health` the final health, `damage` the health the other duelist lost (`DUEL_HEALTH` − the other's final health), so overkill is not counted and damage can be computed from the stored health alone. `move` is the `ChessMove` JSON as on the wire (`{from:{file,rank},to:{file,rank},promotion}`). The caller's role is found by comparing the caller's colour in the match row with the stored attacker side. Accuracy is not sent; a client computes hits / shots (no shots → no accuracy). |
| D5 (Q5) | **Storage:** migration `0004_duels.sql`, table `duels`, primary key `(match_id, seq)`, `match_id` references `matches(id) ON DELETE CASCADE`. Written by `progress::record_result` after the `matches` insert, in the same transaction, one `INSERT` per duel, all with the match row's id (the `Uuid::new_v4()` is bound to a local first and reused); a failing duel insert rolls back the match row and progress too (match-history D3). Matches recorded before this change have no duel rows and answer `duels: []`. |
| D6 (Q6) | **Server only.** A follow-up issue for the client is filed at delivery. |
| D7 | **Counting lives in combat.** Each `Duelist` in `Combat` counts `shots` (every `Shot` pushed) and `hits` (those with `hit`), updated in `Combat::tick`; hits = shots with `hit == true` (every such shot deals at least 1 damage, `shot_damage` floors at 1, so this matches the glossary **Hit**). The fatal tick's shots are counted before its `Outcome` is built, so a record always includes them, also when both die on one tick. Counting never changes damage, health or the shots reported in snapshots. |
| D8 | **Fight time** = `DUEL_TIME_LIMIT` − the time limit left at the end, in whole ms (floored). Pauses do not count (the time limit is frozen while someone is away). A timeout is exactly 60000. An abandonment counts the time fought before the pause. Formula for `Duel::fought(now)`: running (`ends_at` set) → `LIMIT − ends_at.saturating_duration_since(now)`; paused → `LIMIT − time_left`. |
| D9 | **The match collects records.** `Match` keeps `duels: Vec<DuelRecord>`; `end_duel` appends one built from the ending `Duel`, its move and its `Outcome`, before the board changes. `finished()` copies them into `FinishedMatch.duels` in that order; order number = position + 1. |
| D10 | **Types in `services/history.rs`.** `DuelRecord { mv: ChessMove, arena: String, attacker: Piece, defender: PieceKind, winner: DuelRole, reason: DuelEndReason, duration_ms: u32, duelists: [DuelistRecord; 2] }` (index 0 attacker, 1 defender), `DuelistRecord { health: u32, shots: u32, hits: u32 }`. The view: `DuelView`, `DuelistView` (serialised as D4) and `MatchDetail { #[serde(flatten)] entry: HistoryEntry, duels: Vec<DuelView> }`. Pure function `detail_for(account, &MatchRecord, &[DuelRecord]) -> Option<MatchDetail>` (`None` when the account played neither side, like `entry_for`). |
| D11 | **Store seam.** `MatchHistoryStore` gains `detail(account, id) -> Result<Option<(MatchRecord, Vec<DuelRecord>)>, HistoryUnavailable>`: `None` when there is no match `id` with the account on a side. Pg: `SELECT … FROM matches WHERE id = $1 AND (white_account = $2 OR black_account = $2)`, then `SELECT … FROM duels WHERE match_id = $1 ORDER BY seq`. The memory store gains `duels: HashMap<Uuid, Vec<DuelRecord>>` (tests build it as a struct literal, as today; existing tests use `Default::default()` for it). |
| D12 | **Column text** for piece kind, colour, role and duel end reason uses hand-written exhaustive tables (like `reason_text`), each with a test that it equals the serde (wire) name and round-trips. A duel row with text the tables never write is skipped with a warning (as an unknown match row is); the match itself still answers. Squares are stored as four `SMALLINT`s (file, rank 0–7) plus `promotion TEXT NULL`. Writes cast explicitly (`i16` squares, `i32` counts, health and ms; sqlx has no unsigned binds). Reading a row back is a pure function `DuelRow::record(self) -> Option<DuelRecord>` that uses `try_from`, never `as`: a negative or out-of-range number (square outside 0–7, negative count) or unknown text skips the row. |
| D13 | **Docs.** CLAUDE.md and AGENTS.md (identical): the current-code line gains the duels and the detail endpoint; the mirror rule is unchanged until the client mirrors the duel JSON (follow-up). |

## Data model

`server/migrations/0004_duels.sql`:

```sql
CREATE TABLE duels (
    match_id        UUID NOT NULL REFERENCES matches(id) ON DELETE CASCADE,
    seq             SMALLINT NOT NULL,            -- 1 = first decided duel
    from_file       SMALLINT NOT NULL, from_rank SMALLINT NOT NULL,
    to_file         SMALLINT NOT NULL, to_rank   SMALLINT NOT NULL,
    promotion       TEXT,                         -- piece kind, NULL = none
    arena           TEXT NOT NULL,
    attacker_color  TEXT NOT NULL CHECK (attacker_color IN ('white', 'black')),
    attacker_piece  TEXT NOT NULL,
    defender_piece  TEXT NOT NULL,
    winner          TEXT NOT NULL CHECK (winner IN ('attacker', 'defender')),
    reason          TEXT NOT NULL,
    duration_ms     INTEGER NOT NULL,
    attacker_health INTEGER NOT NULL, defender_health INTEGER NOT NULL,
    attacker_shots  INTEGER NOT NULL, defender_shots  INTEGER NOT NULL,
    attacker_hits   INTEGER NOT NULL, defender_hits   INTEGER NOT NULL,
    PRIMARY KEY (match_id, seq)
);
```

## Expected behaviours (tests)

Combat / duel (`server/src/game/duel/tests.rs`, `combat.rs` tests):

- C1: a duelist pulls N times at the opponent in open ground, every shot hits → its shots = N, hits = N; the other's 0/0.
- C2: a pull whose shot is stopped by cover or misses → shots +1, hits +0.
- C3: one shotgun pull → shots += pellet count, hits = pellets that struck.
- C4: fight time — elimination after the duel ran 2 s → 2000; a timeout → 60000; away after 5 s, then abandoned → 5000 (the paused grace is not counted); away at 5 s, back, 3 s more, away again, abandoned → 8000.
- C5: both duelists eliminated on one tick → the outcome goes to the defender and both counts include that tick's shots.

Match (`server/src/game/tests.rs`):

- G1: a match with two decided duels → `finished(..).duels` has both, in order, each with its move, arena name, attacker side and piece, defender piece, winner, reason, healths and counts.
- G2: a resignation during a duel → the running duel is not in `duels`; earlier decided duels stay.
- G3: a match with no capture → `duels` is empty.

History view (`server/src/services/history.rs` tests):

- H1: the attacker's account sees `role: attacker`, its own counts under `you`, `won: true` when the attacker won; the defender's account sees the same duel mirrored with `won: false`.
- H2: `damage` = 100 − the other's final health (an eliminated opponent → 100; a timeout 70 vs 40 → you 60 / opponent 30).
- H3: the serialised detail is exactly the documented shape (entry fields flat, `duels` array with `order` starting at 1).
- H4: piece/colour/role/end-reason column text equals the wire name and round-trips; unknown text reads as nothing.
- H5: an account on neither side → `None`.
- H6: `DuelRow::record`: a good row converts (arena name, move with promotion, counts carried through); unknown piece/colour/role/reason text, a square outside 0–7 and a negative count each give `None`.

Endpoint (`server/src/gateway/history.rs` tests):

- E1: own match with duels → 200, entry fields plus `duels` in order from the caller's side.
- E2: own match with no duel records → 200, `duels: []`.
- E3: another account's match, an unknown UUID, and `not-a-uuid` → 404 `{"error":"match not found"}`.
- E4: no / unknown token → 401; missing history or session store, or a failed read → 503 (same bodies as the list).

Manual (real Postgres + Redis, `docker compose up -d`):

- M1: two accounts play a match with a capture, the duel times out (60 s), then one resigns → `GET /api/me/matches/{id}` for each shows one duel mirrored; `duels` table has one row. Automated: `pg_record_result_writes_progress_match_and_duels`, `pg_history_detail_returns_the_duels_in_order` (#60).
- M2: resign during a duel → the match row exists, no duel row for it. Automated: `pg_history_detail_returns_the_duels_in_order` (#60).
- M3: `GET /api/me/matches/{id}` with the other player's token on a third account's match → 404. Automated: `pg_history_detail_returns_the_duels_in_order` (#60).

## Affected files

- `server/migrations/0004_duels.sql` (new).
- `server/src/game/duel/combat.rs`: per-duelist shot/hit counters, accessor.
- `server/src/game/duel/mod.rs`: `Duel::fought(now) -> Duration` (slice 1; the counts are read with `Combat::shot_count`); `Duel::record(mv, outcome, now) -> DuelRecord` (slice 3, once the type exists).
- `server/src/game/mod.rs`: `duels` field, `end_duel` appends, `finished` passes them.
- `server/src/services/progress.rs`: `FinishedMatch.duels`, duel inserts in `record_result`.
- `server/src/services/history.rs`: `DuelRecord`, `DuelistRecord`, views, `detail_for`, column tables, `detail` on the store (Pg + memory).
- `server/src/gateway/history.rs`: the detail route.
- `GLOSSARY.md` (**Duel record**, **Accuracy**: done), `CLAUDE.md` + `AGENTS.md`.

## Slices

1. Combat counts shots and hits; `Duel` reports fight time (C1–C4).
2. History types: `DuelRecord`, the caller's view, `detail_for`, column tables (H1–H5).
3. Match collects `DuelRecord`s into `FinishedMatch.duels` (G1–G3).
4. Write: migration + `record_result` duel inserts (manual M1/M2 rows in `duels` via psql). Automated: `pg_record_result_writes_progress_match_and_duels` (#60).
5. Read: `DuelRow::record` (H6) + Pg `detail`.
6. Endpoint `GET /api/me/matches/{id}` with the memory store (E1–E4); docs (D13: CLAUDE.md and AGENTS.md kept identical); manual M1–M3 through the endpoint.

`game::duel` imports `services::history::DuelRecord` from slice 3 on (as `game/mod.rs` already imports `services::progress`).
