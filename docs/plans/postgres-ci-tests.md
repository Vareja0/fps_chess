# Plan: Postgres integration tests in CI

Issue: #60. Relies on [GLOSSARY.md](../../GLOSSARY.md) (**Account**, **Progress**, **Rating**, **Rating deviation**, **Match history**, **Duel record**, **Guest**, **Account deletion**, **Leaderboard**, **Time control**) and ADR-0009 (accounts in PostgreSQL), ADR-0012 (Glicko-2; migration 0007). No new glossary term (test infrastructure is not domain language) and no ADR (the harness is cheap to replace).

## Goal

The SQL the server runs (all migrations applied from empty, the 0006 and 0007 backfills, `progress::record_result`, the Pg account and history stores) is checked automatically against a real PostgreSQL on every push and pull request, replacing the plans' manual SQL checks. Locally `cargo test --workspace` stays database-free.

## Out of scope

- Redis in CI (the `#[ignore]`d `RedisAttemptStore` test of #58): follow-up issue #80 (D10).
- Browser and `curl` manual steps in the old plans (they check the UI and the endpoints, which the router tests already cover with memory stores).
- Changing any production SQL or schema. If a test finds a bug, stop and tell the user.
- `#[sqlx::test]` (it cannot skip without a database, D3).

## Decisions

| # | Decision |
|---|---|
| D1 (Q1) | **`TEST_DATABASE_URL` turns the tests on**, not `DATABASE_URL` (a developer's exported dev URL must not silently run them). It names a server and a database the tests may connect to and run `CREATE DATABASE` / `DROP DATABASE` from (e.g. `postgres://fps_chess:fps_chess@localhost:5432/fps_chess` against `docker compose up -d`, the same URL CI uses). |
| D2 (Q2) | **Skip locally, never in CI.** With `TEST_DATABASE_URL` unset or empty, a Pg test prints `skipped: TEST_DATABASE_URL unset` to stderr and returns (passes). If the `CI` environment variable is non-empty (GitHub sets `CI=true`; `ci = env::var("CI").is_ok_and(|v| !v.is_empty())`) and `TEST_DATABASE_URL` is unset, it panics: `TEST_DATABASE_URL must be set in CI`. So a developer shell with `CI` exported and no database fails the `pg_` tests: noted in `.env.example` and CLAUDE.md. |
| D3 (Q3) | **Own helper, one fresh database per test.** `#[cfg(test)] pub mod test_db` in `server/src/storage/`. `TestDb::fresh()` connects to `TEST_DATABASE_URL`, runs `CREATE DATABASE fps_test_<uuid simple>`, connects a pool (max 5 connections) to it, applies every migration (`sqlx::migrate!("./migrations")`) and returns it. The per-test URL is `PgConnectOptions::from_str(TEST_DATABASE_URL)?.database(name)`; `CREATE`/`DROP DATABASE` run on a short-lived admin connection to `TEST_DATABASE_URL` itself. `TestDb::at(version)` applies only the migrations with `version <= version`: `Migrator` is not `Clone`, so a new `Migrator { migrations: Cow::Owned(migrate!().iter().filter(..).cloned().collect()), ignore_missing: false, locking: true, no_tx: false }`; `migrate_rest()` then runs the full `migrate!()` on the same database (the applied versions are a prefix with matching checksums). `close(self)` closes the pool and runs `DROP DATABASE ... WITH (FORCE)` (PostgreSQL ≥ 13; CI and compose run 16; the user needs CREATEDB, which the superuser in both has); every test calls it last, and a failing drop only prints a warning. A database left by a panicking test is accepted (CI's server is thrown away; locally `fps_test_*` databases can be dropped by hand). Return type `Option<TestDb>` (`None` = skipped, D2). |
| D4 (Q4) | **Tests live next to the code they check**, in the module's existing `#[cfg(test)] mod tests`, named `pg_<behaviour>`: migrations in `storage/mod.rs`, `record_result` in `services/progress.rs`, the history store in `services/history.rs`, the account store and standings in `services/accounts.rs`. Each test uses `#[tokio::test]` and starts with `let Some(db) = TestDb::fresh().await else { return };`. |
| D5 (Q5) | **Coverage = the issue's five cases plus every manual SQL check of the old plans** (list in Expected behaviours). Browser and `curl` steps stay manual (out of scope). |
| D6 | **Rollback is forced with a test-only trigger**: the test creates a PL/pgSQL function and a `BEFORE INSERT ON duels` trigger that `RAISE EXCEPTION`s, in its own fresh database. No production code or schema changes. |
| D7 | **Fixtures through the production code where possible**: accounts are created with `PgAccountStore::create` (so `progress` rows exist exactly as in production). Raw SQL only for what production never does (seeding pre-migration rows, removing a `progress` row, deleting an account mid-match, holding a lock). |
| D8 (Q7) | **CI**: the existing `rust` job gains a `services.postgres` (`postgres:16`, user/password/db `fps_chess`, port 5432 mapped, `pg_isready` health check). Only the `cargo test --workspace` step gets `TEST_DATABASE_URL: postgres://fps_chess:fps_chess@localhost:5432/fps_chess`. No new job. |
| D9 (Q8) | **Old plans are marked, not rewritten**: each manual SQL check that a test now covers gets ` Automated: \`<test name>\` (#60).` appended; its text stays. |
| D10 (Q6) | **Redis in CI is a follow-up issue**, filed at delivery: run the `#[ignore]`d Redis tests against a `redis` service. |
| D11 | **Times are fixed literals** (`2026-01-01T12:00:00Z` style) where a value is asserted, so tests are deterministic; Glicko ratings are asserted by relation (winner's rating up, loser's down, history after = progress rating) or against `progress::rate` called with the same inputs, never against hand-copied floats. |

## Expected behaviours (tests)

Harness (`storage/mod.rs`):

- **H1** `pg_migrations_apply_from_empty`: `TestDb::fresh()` → tables `accounts`, `progress`, `matches`, `duels` exist; the versions in `_sqlx_migrations` equal those of `sqlx::migrate!("./migrations").iter()`, all `success`.
- **H2** `skip_rule_skips_locally_but_panics_in_ci` (no `pg_` prefix: not a database test): the pure function `skip_or_panic(url: Option<&str>, ci: bool) -> Option<&str>` (what `fresh` uses): `(None, false)` → `None`; `(Some(""), false)` → `None`; `(Some(url), _)` → `Some(url)`; `(None, true)` panics with `TEST_DATABASE_URL must be set in CI`.

Migrations (`storage/mod.rs`):

- **H3** `pg_0007_backfills_deviation_from_games_played`: `TestDb::at(6)`; insert accounts and `progress` rows with `matches_played` 0, 15, 30, 45 (raw SQL, D7); `migrate_rest()` → `rating_deviation` 350, 250, 150, 150 (to 1e-9); `volatility` 0.06; `last_rated_at` NULL; `rating` unchanged.
- **H4** `pg_0006_old_matches_read_10_0` (time-controls H4): `TestDb::at(5)`; insert one `matches` row (raw); `migrate_rest()` → its `time_control` is `10+0`.

`record_result` (`services/progress.rs`):

- **P1** `pg_record_result_writes_progress_match_and_duels`: account `neo` (white, created through the store) beats a guest `Guest-1` by checkmate with two duel records (a guest is rated against as 1200 with deviation 350, ADR-0012) → `progress`: played 1, won 1, drawn 0, rating > 1200, deviation < 350, `last_rated_at` = finished_at; one `matches` row: white_account = neo's id, black_account NULL, names, white before 1200 / after = progress rating, black ratings NULL, winner `white`, reason `checkmate`, started/finished at, `time_control` as given; two `duels` rows, seq 1 and 2, columns equal to `DuelRow::new` of each record (match-history M2, duel-detail M1).
- **P2** `pg_record_result_skips_guest_only_matches` (match-history M4): two guests → no `matches` row, no `duels` rows.
- **P3** `pg_record_result_stores_draws_and_forfeits` (match-history M5): a draw by agreement between two accounts → `winner` NULL, both `matches_drawn` 1; a forfeit (`opponent_left`) → `reason = 'opponent_left'`, winner set.
- **P4** `pg_record_result_without_a_progress_row` (match-history M6): two accounts, one's `progress` row deleted (raw) → the match row is inserted with that side's ratings NULL; the other account's progress is updated.
- **P5** `pg_record_result_writes_a_deleted_account_as_a_guest` (account-settings): white's account deleted (raw `DELETE FROM accounts`) before `record_result` → `white_account` NULL, white name kept, white ratings NULL; black's progress updated.
- **P6** `pg_record_result_rolls_back_on_a_failed_duel_insert`: the D6 trigger installed; account vs guest with one duel → `record_result` returns `Err`; `progress` unchanged (played 0, rating 1200, deviation 350), no `matches` row, no `duels` row.
- **P7** `pg_record_result_records_nothing_when_all_accounts_deleted`: both accounts deleted before `record_result` → `Ok`, no `matches` row, no `duels` row (the "all guests after drop" rollback branch).

History store (`services/history.rs`):

- Match ids: `record_result` generates the id and does not return it, so tests read it back (`SELECT id FROM matches WHERE finished_at = $1`, each match with a distinct `finished_at`) and build the expected `MatchRecord` with it.
- **R1** `pg_history_reads_back_what_was_written`: three matches recorded for `neo` with finished_at t1 < t2 < t3 → `recent(neo, 2)` returns the t3 then t2 records, each equal to the `MatchRecord` built from what was written (names, ratings, result, time control; the expected ratings are read from the `progress` row right after each `record_result`, the before rating being the previous after, starting at 1200); `recent(other account, 20)` → empty.
- **R2** `pg_history_detail_returns_the_duels_in_order` (duel-detail M1–M3): `detail(neo, id)` → the record and its two `DuelRecord`s equal to the written ones, in seq order; a match without duels → `Some` with empty duels (duel-detail M2); `detail(third account, id)` → `None`; `detail(neo, random uuid)` → `None`.

Account store and standings (`services/accounts.rs`):

- **A1** `pg_accounts_create_and_log_in`: `create("Neo", pw)` → `Ok`, fresh summary (rating 1200, provisional); `create("neo", pw)` → `UsernameTaken`; `verify_login("NEO", pw)` → `Ok` with username `Neo`; wrong password and unknown user → `WrongCredentials`.
- **A2** `pg_accounts_profile_change_password_and_delete`: `profile(id)` → the stored record; `change_password(id, wrong, new)` → `WrongPassword`; `change_password(id, pw, new)` → `Ok`, then `verify_login` works with `new` only; `delete(id, wrong)` → `WrongPassword`; `delete(id, new)` → `Ok`, then `profile(id)` → `None`, the `progress` row is gone, the username can be created again; `delete(random, _)` → `NoAccount`.
- **A3** `pg_account_deletion_waits_for_a_recording_match` (account-settings concurrency): a transaction holds `SELECT id FROM accounts WHERE id = $1 FOR KEY SHARE`; `delete(id, pw)` spawned on a second `PgAccountStore::new(pool.clone())` (the store is not `Clone`); the test polls `pg_stat_activity` (every 50 ms, up to 30 s) until a backend of this database shows `wait_event_type = 'Lock'`, and asserts the spawned delete is not finished; the transaction commits → `delete` returns `Ok` within 30 s and the account is gone. (Polling, not a fixed sleep: argon2 verify in a debug build takes a variable time before the `DELETE`.)
- **A4** `pg_standings_list_only_established_accounts` (leaderboard manual): three accounts; raw SQL sets deviations 80 (last rated yesterday), 80 (last rated two years ago) and 350 → `standings()` returns exactly the two with deviation 80, with the stored values (its SQL prefilters `rating_deviation <= 110`, dropping the 350 one); `leaderboard::rank(standings, now)` with a fixed `now` literal (D11; "yesterday" and "two years ago" relative to it) keeps only the one rated yesterday. The test first asserts `progress::provisional_now` is `true` for the two-year-old stored value and `false` for yesterday's, so the expectation follows from the Glicko aging rather than being assumed.

## Edge cases and errors

- `TEST_DATABASE_URL` points at an unreachable server: `fresh` panics with the connect error (a misconfiguration, not a skip).
- Parallel tests: each owns a uniquely named database, so cargo's parallel test threads do not interfere. The CI server's `max_connections` (100) covers 5 per test pool plus one admin connection per test at the default thread count; `fresh` holds its admin connection only while creating and dropping.
- A test that panics leaves its database (D3).
- The `fps_test_` prefix keeps test databases recognisable; nothing else is ever dropped.

## Affected files and interfaces

- `server/src/storage/mod.rs`: `#[cfg(test)] pub mod test_db` (D3) with `TestDb { pub pool: PgPool, .. }`, `fresh()`, `at(version)`, `migrate_rest(&self)`, `close(self)`, `skip_or_panic`; tests H1–H4.
- Shared fixtures: `history.rs`'s test duel builders move to a `#[cfg(test)] pub mod fixtures` in `services/history.rs` (used by its own tests and by `progress.rs`'s P tests), moved in slice 3 when `progress.rs` first needs them; only the builders P1–P7 use are moved.
- `server/src/services/progress.rs`, `history.rs`, `accounts.rs`: `pg_` tests (no production change).
- `.github/workflows/ci.yml`: the postgres service and the test step's env (D8).
- `CLAUDE.md` and `AGENTS.md` (identical): the Tests command notes `TEST_DATABASE_URL` (Pg tests, skipped when unset).
- `.env.example`: a commented `TEST_DATABASE_URL`.
- Old plans (D9): `accounts.md`, `match-history.md`, `duel-detail.md`, `account-settings.md`, `leaderboard.md`, `time-controls.md`, `glicko-ratings.md` where it lists 0007 checks.

## Slices

1. **Harness, H1, H2, CI**: `test_db`, the skip rule, migrations from empty; the CI service and env (so every later slice runs in CI); `.env.example`, CLAUDE.md/AGENTS.md command line.
2. **Migration backfills**: `at`/`migrate_rest`, H3, H4.
3. **`record_result` writes**: P1–P7.
4. **History store reads**: R1, R2.
5. **Accounts and standings**: A1–A4.
6. **Docs and follow-up**: old plans marked (D9); file the Redis-in-CI issue (D10). The checks to mark:
   - `accounts.md` slice 1 "fresh compose stack boots and applies 0001+0002" → H1.
   - `match-history.md` M1 → H1; M2 → P1; M4 → P2; M5 → P3; M6 → P4; "SQL is checked manually (M1, M2)" in slice 3 → H1, P1.
   - `duel-detail.md` M1 → P1, R2; M2 → R2; M3 → R2; slice 4 "(manual M1/M2 rows in `duels` via psql)" → P1.
   - `account-settings.md` the deleted-white-account match row → P5; the `FOR KEY SHARE` concurrency check → A3.
   - `leaderboard.md` "the query on the dev database lists only deviation ≤ 110 accounts" → A4.
   - `time-controls.md` H4 → H4.
   - `glicko-ratings.md`: any manual 0007 check → H3 (marked only if present).

`server` is a bin crate: even under `cfg(test)` an unused item fails `clippy -D warnings`, so each slice adds only the helpers its own tests use (`at`/`migrate_rest` in slice 2, fixtures in slice 3).

Each slice runs locally against `docker compose up -d` with `TEST_DATABASE_URL=postgres://fps_chess:fps_chess@localhost:5432/fps_chess cargo test -p server pg_`, and with the variable unset (every `pg_` test skips).
