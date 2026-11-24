# Plan: Glicko-2 ratings (replace the placeholder Elo)

Issue: #30. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Rating**, updated; **Rating deviation** and **Provisional
rating**, new; **Account**, **Guest**, **Progress**, **Match history**, **Header**, **Home**, **Profile page**),
[ADR-0012](../adr/0012-glicko-2-ratings.md) (new; supersedes ADR-0009's placeholder Elo), plans
[accounts](accounts.md) D4/D13, [match-history](match-history.md) D3, [player-hub](player-hub.md) D18.
Qn = the grilling questions (all answered "yes"); Rn = plan-review findings.

## Goal

After every finished match with an account in it, each account's **Rating** is updated with Glicko-2 instead of
Elo K=32: new and long-inactive accounts move fast, settled ones slowly, a guest opponent moves an account little.
The client marks a **Provisional rating** with "?".

## Out of scope

Per-time-control ratings (#43); recomputing old matches' history ratings; showing the deviation number itself;
matchmaking by rating; rating floors other than today's clamp at 0.

## Decisions

| # | Decision |
| --- | --- |
| D1 | **Algorithm** (Q1): Glicko-2 (Glickman, "Example of the Glicko-2 system"), each match its own rating period. `server/src/services/rating.rs` (new, pure): `pub struct Glicko { pub rating: f64, pub deviation: f64, pub volatility: f64 }`; `pub fn update(player: Glicko, results: &[(Glicko, f64)]) -> Glicko` (score 1 / 0.5 / 0) implementing steps 2–8 of the paper with τ = 0.5 and the Illinois algorithm for the volatility (step 5.1: `A = ln σ²`; `B = ln(Δ² − φ² − v)` if `Δ² > φ² + v`, else `B = A − kτ` for the smallest k = 1, 2, … with `f(A − kτ) ≥ 0`; step 5.2: iterate until `|B − A| ≤ ε = 1e-6`, at most 100 iterations, after which the current estimate is taken) (R7, round 2); scale conversion `μ = (r − 1500)/173.7178`, `φ = RD/173.7178`. A match calls it with one result per side, both sides from their pre-match values **after aging** (D5): each account side is aged first, and the aged values are used both as that side's player and as the other side's opponent; `GUEST` is never aged (R2). The constants (1200, 350, 0.06, τ, the 110 threshold) live only on the server: the client receives only `provisional: bool` (R14). |
| D2 | **Scale and storage** (Q2): new accounts start at rating 1200, deviation 350, volatility 0.06. `progress.rating` stays `INTEGER` (the new rating rounded half away from zero, clamped at 0, as today); migration `0007_glicko.sql` adds `rating_deviation DOUBLE PRECISION NOT NULL DEFAULT 350`, `volatility DOUBLE PRECISION NOT NULL DEFAULT 0.06`, `last_rated_at TIMESTAMPTZ NULL`. The stored deviation and volatility are the unrounded results. The update reads the stored integer rating as `f64`. |
| D3 | **Guests** (Q3): a guest side is `Glicko { rating: 1200, deviation: 350, volatility: 0.06 }` (`GUEST`), used as the opponent and never written. A missing progress row also counts as `GUEST` (as today with 1200). |
| D4 | **Existing accounts** (Q4): the migration keeps `rating`, sets `rating_deviation = GREATEST(150.0, 350.0 - matches_played * 200.0 / 30.0)` (float arithmetic, R1: 0 games → 350, 15 → 250, 30 → 150, 100 → 150), volatility 0.06, `last_rated_at` NULL. Accepted (R15): a migrated account's first match after the migration is not aged (no `last_rated_at` yet). |
| D5 | **Inactivity** (Q5): before a match, an account's deviation grows by the days since its `last_rated_at` (fractional days, `(finished_at − last_rated_at)` in seconds / 86 400): `φ ← min(√(φ² + days·σ²), 350/173.7178)`; `last_rated_at` NULL (never rated) → no growth. After the update `last_rated_at = GREATEST(last_rated_at, finished_at)` (two matches finishing out of order never move it backwards). Pure: `rating::age(g: Glicko, days: f64) -> Glicko` (days ≤ 0 or non-finite → unchanged; so a `finished_at` before `last_rated_at` ages nothing). σ = 0.06 makes the growth mild (deviation 50 → ≈ 75 after 30 days); accepted. |
| D6 | **Provisional** (Q6): `rating::provisional(deviation) = deviation > 110`, judged on the deviation **aged to the time of the read** (R8): `/api/me` and login read `rating_deviation`, `volatility`, `last_rated_at` and compute `provisional(age(stored, days since last_rated_at until now).deviation)`, so a long-absent account shows "?" again. The login summary cached in the session goes stale after a match (existing behaviour, ADR-0009); `/api/me` is fresh. `AccountProfile` (`GET /api/me`) and `AccountSummary` (the login/`welcome` summary) gain `provisional: bool` (`#[serde(default)]` on the summary for old payloads). The client shows "?" after the rating where it shows one today: the Header (`Rating 1234?`), Home's rating tile, the Profile page. Pure text helper `ratingText(rating, provisional)` in `client/src/ui/text.ts` (`"1234?"` / `"1234"`). `client/src/net/profile.ts` (`Profile`, `parseProfile`) and `client/src/net/auth.ts` / `protocol.ts` (`AccountSummary`) mirror the field; a missing `provisional` parses as `false`. The client's cached-summary sync (`clientFlow.ts` ~401-407, which copies and compares `username, matches_played, matches_won, rating` from a fresh `/api/me`) also copies and compares `provisional`, so the Header's "?" follows a fresh profile. Call sites (R12): `menu.ts` Header (`applyWho`, ~217), Profile (~399 fresh, ~408 cached), and `homeTiles` in `text.ts` (fresh and cached). No explanation tooltip (deliberately omitted; the glossary defines it). `AccountProfile` keeps `Eq`: it carries only the `provisional: bool`, never the f64 deviation (R5). |
| D7 | **Scope** (Q7): one rating for all time controls; History and the rating graph keep integer before/after ratings (the rounded new rating, as written). |
| D8 | **Wiring**: `progress.rs` keeps the transaction shape: rows read `FOR UPDATE` (now `rating, rating_deviation, volatility, last_rated_at`), new values computed once by `rate(sides, before: [Option<Stored>; 2], at) -> [Option<Stored>; 2]` (pure; `Stored { rating: i32, deviation, volatility, last_rated_at }`), written back (`rating`, `rating_deviation`, `volatility`, `last_rated_at`, plus the existing played/won/drawn counters), and the same results feed `history_sides` (so history's after-ratings equal the written ones). `elo` and `K` are removed. Guard (R3): if `update` gives a non-finite rating, deviation or volatility for a side, that side keeps its previous rating/deviation/volatility (logged), its counters (played, won, drawn) still update and `last_rated_at` is set; its history after-rating equals its before-rating; the other side is unaffected. Reads (R6): the profile query adds `COALESCE(p.rating_deviation, 350)`, `COALESCE(p.volatility, 0.06)`, `p.last_rated_at` (a missing row reads as provisional); the login query (inner join) adds the three columns. SQL is not run in CI (player-hub D3 convention): the changed statements (`record_result`'s SELECT and UPDATE, the login and profile SELECTs, migration 0007) are checked by hand and with a local `sqlx migrate run` (R11). |
| D9 | **Docs**: ADR-0012 (done); GLOSSARY (done); ADR-0009's Elo lines (~46-47) point to ADR-0012; `progress.rs`'s module docs; the `AccountSummary` protocol mirror (`shared/src/protocol.rs` ↔ `client/src/net/protocol.ts`) gains `provisional` (R13); CLAUDE.md + AGENTS.md (identical): "progress (played, won, drawn, rating)" mentions Glicko-2 and the provisional mark; the AccountProfile mirror line includes `provisional`. |

## Expected behaviours (tests)

`server/src/services/rating.rs`:

- G1 (D1): Glickman's worked example: player 1500 / 200 / 0.06 against (1400, 30) win, (1550, 100) loss, (1700, 300)
  loss, τ = 0.5 → rating 1464.06 (±0.01), deviation 151.52 (±0.01), volatility 0.05999 (±0.00001).
- G2 (D1, R9): two equal fresh accounts (1200/350/0.06), unrounded `update`: the winner gains exactly what the loser loses (±1e-9) — after rounding to integers the two deltas may differ by 1; the
  winner's new rating > 1200; both deviations shrink.
- G3 (D1): a draw between equal fresh accounts leaves both ratings at 1200 (±1e-9) and shrinks both deviations.
- G4 (D1): beating the same 1500/60 opponent moves a 1500/350 player more than a 1500/60 player.
- G1c (D1): extreme cases stay finite: a 4200/30 player losing to a 1200/30 one, and a 1200/350 player beating a 4200/30 one.
- G5 (D3): a 1500/60 account losing or drawing to `GUEST` moves less than the same result against a 1200/60 account. (Implementation finding: an expected *win* against the weaker guest gains slightly *more* than against a known 1200, about 0.161 vs 0.152 in Glicko-2 units, because the guest might really be stronger; that is Glicko-2 as designed, so the test covers loss and draw.)
- G6 (D5): `age` grows the deviation with days (30 days > 1 day > 0 days = unchanged) and never past 350; non-finite or
  negative days → unchanged.
- G1b (D1, R7): a single win where `Δ² ≤ φ² + v` (an even match against an opponent of equal rating and deviation 350) converges (no hang) to a finite volatility.
- G7 (D6): `provisional(110.0)` false, `provisional(110.1)` true.

`server/src/services/progress.rs`:

- R1 (D8): `rate` for an account vs a guest: only the account's side is `Some`; its `last_rated_at` is the match time;
  its rating is the rounded Glicko rating.
- R2 (D5, D8): an account whose `last_rated_at` is 60 days before the match moves more than the same account rated
  the same day.
- R3 (D8): `history_sides`' after-ratings equal `rate`'s written ratings (white and black, win, loss, draw).
- R4 (D2): a rating that would go below 0 is written as 0.
- R5 (D1, R2): both accounts aged: an opponent whose `last_rated_at` is years back (implementation: at 60 days the effect is under the integer rounding) (wider deviation) moves the player less than the same opponent rated today.
- R6 (D8, R3): with a non-finite update for one side (forced through a test hook, `rate_with` taking the update function), that side keeps its previous rating/deviation/volatility and gets `last_rated_at`; the other side is updated normally.
- Existing progress tests (scores, updates for guests) adapted; Elo-number tests replaced.

Accounts / API:

- A1 (D6): `AccountProfile` and `AccountSummary` serialize `provisional`; an old summary JSON without it deserializes with
  `false`. `MemoryAccountStore` gains a deviation per account (`set_deviation(username, f64)` for tests, fresh accounts
  350) and computes `provisional` like the SQL store (R5): 200 → true, 80 → false; a fresh account is provisional. `set_deviation` updates what both `summary()` (login) and `profile()` (`/api/me`) report, and a test checks the two agree.
- A2 (D6, R8): `provisional_now(stored, last_rated_at, now)`: a deviation of 80 last rated 2 years ago reads as
  provisional; rated today, not.

Client (Vitest):

- C1 (D6): `ratingText(1234, true)` = `"1234?"`, `ratingText(1234, false)` = `"1234"`.
- C2 (D6): `parseProfile` and the auth parser accept `provisional: true/false`, and a body without it parses as
  `false`; a non-boolean `provisional` is rejected.
- C4 (D6): `clientFlow` replaces the cached summary when a fresh profile's `provisional` differs (true → false), so the Header drops the "?".
- C3 (D6): `homeTiles` shows `"1234?"` for a provisional fresh profile and for a provisional cached summary.

Migration (by inspection and a local `sqlx migrate run`): 0007 applies on a database with existing progress rows and
sets the deviations per D4.

## Edge cases

- Both sides accounts with the same `last_rated_at` absent (first match ever): no aging.
- A match where the progress row is missing: counted as `GUEST`, nothing written for it (as today, logged).
- Non-finite results (shouldn't happen): `update` stays pure and may return NaN; `rate` guards (D8).
- Concurrent matches of one account: unchanged (rows locked in account-id order).

## Affected files

- New: `server/src/services/rating.rs` (+ `mod.rs`), `server/migrations/0007_glicko.sql`.
- Changed: `server/src/services/progress.rs`, `server/src/services/accounts.rs` (profile/summary provisional, the
  SELECTs read the new columns, `MemoryAccountStore`, `fresh_summary`, `AccountProfile::summary`), every `AccountSummary { … }`
  literal and JSON-shape assertion (R4): `shared/src/protocol.rs` (~573 test), `server/src/services/session_tokens.rs` (~174),
  `server/src/gateway/me.rs` (~91, ~140), `gateway/mod.rs` (~201, ~218), `gateway/auth.rs` (~254), `gateway/history.rs`
  (~210); client fixtures `auth.test.ts`, `hub.test.ts`, `clientFlow.ts` / `clientFlow.test.ts`, `profile.test.ts`,
  `text.test.ts`, `net/protocol.ts` (~99), `shared/src/protocol.rs` (`AccountSummary.provisional`),
  `client/src/net/profile.ts`, `client/src/net/auth.ts`, `client/src/net/protocol.ts`, `client/src/ui/text.ts`,
  `client/src/ui/menu.ts` (Header, Profile use `ratingText`), tests, docs (D9).

## Implementation order

1. `rating.rs`: `Glicko`, `update`, `age`, `provisional` (G1–G7).
2. `progress.rs` pure part: `rate` (+ `rate_with`), `history_sides` on Glicko (R1–R6), no DB.
3. (Done together with step 2: `record_result` must switch to `rate` for the code to compile.) Migration 0007 and the SQL in `record_result` (checked by hand + local `sqlx migrate run`, D8).
4a. The `provisional` field on `AccountProfile` / `AccountSummary` and every literal (hard-coded `false`), green build.
4b. `provisional_now`, the login/profile SELECTs, `MemoryAccountStore` (A1, A2); needs 0007's columns.
5. Client: mirrors, `ratingText`, Header/Home/Profile (C1–C3).
6. Docs (D9).
