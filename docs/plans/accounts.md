# Plan: accounts — signup/login, Redis sessions, progress per match

Issue: #13. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Account**, **Guest**, **Username**, **Display name**,
**Session token**, **Progress**, **Rating**), [ADR-0002](../adr/0002-threejs-client-with-hand-mirrored-protocol.md),
[ADR-0006](../adr/0006-rejoin-by-per-match-token.md) (the rejoin token is a different thing),
[ADR-0009](../adr/0009-accounts-password-login-redis-sessions.md). Filed for later: #30 (rating algorithm), #31 (match history).

## Goal

Players can create an account (username + password, argon2id) and log in over REST; the server
hands back an opaque session token stored in Redis; the WebSocket `join` carries the token so the
player competes as their account; after each match the server updates both seats' progress
(matches played, wins, Elo rating). Guests keep playing exactly as today, in the same queue,
with nothing persisted.

## Out of scope

OAuth providers (later login method on the same table); match history (#31); rating algorithm
beyond placeholder Elo K=32 (#30); password reset / email flows; ranked or split queues;
anti-smurf measures; rate limiting of the auth endpoints.

## Decisions

| # | Decision |
| --- | --- |
| D1 (Q1) | **REST auth, token in `join`.** `POST /api/auth/signup` `{username, password}` → 201, `POST /api/auth/login` → 200, both return `{token, account}` where `account` is `AccountSummary { username, matches_played, matches_won, rating }`. `POST /api/auth/logout` with `Authorization: Bearer {token}` → 204 — idempotent: unknown token, missing header, or malformed (non-Bearer) Authorization header are all a 204 no-op (no storage is needed to delete nothing); also returned when the stores are absent. Errors are JSON `{error: string}`: 400 invalid username/password, 401 wrong credentials, 503 accounts unavailable; anything else (validation passed but the insert/session failed) is 500. Axum's malformed-JSON / missing-body rejections are mapped to the same `{error}` shape with status 400, so the error contract is uniform. Handlers in `server/src/gateway/auth.rs`, routes registered in `gateway/mod.rs`. The 409/401 mappings live in the store layer (D14), not the handler. |
| D2 (Q2) | **Invalid token rejects the join.** `Join{token}` that misses Redis → `ServerMessage::AuthFailed`, the session stays `Idle` and is never queued. A token sent while the session store is absent (no Redis configured) behaves exactly like a miss — `AuthFailed`, never a silent guest downgrade. The client clears its stored token and shows the main menu with a "login expired — play as guest" note; the player's next Play is a guest join. |
| D3 (Q3) | **One mixed queue.** Matchmaking is untouched except that `Seat` carries an optional account identity; only seats with an account persist progress. Guest-vs-guest matches write nothing. The matchmaker never pairs two seats carrying the same `AccountIdentity.id` (same account queued twice — two tabs): the front seat pairs with the first queued seat carrying a different account id (guests always qualify), so a duplicate of the front seat waits instead of meeting itself. |
| D4 (Q4) | **Placeholder Elo, real updates.** `elo(rating_a, rating_b, score_a) -> (ra', rb')`, K=32, expected `1/(1+10^((rb-ra)/400))`, draw 0.5, ratings rounded to nearest (`f64::round`, half away from zero) and clamped at 0; guests count as 1200. A finished match updates both accounts in one transaction (read both ratings `FOR UPDATE`, write back). Better algorithm: #30. |
| D5 (Q5) | **No match history** in this feature (#31). The motivation mentions it; this plan deliberately delivers rating + counters only. |
| D6 (Q6) | **Minimal client login UI.** The menu gains username/password inputs with Log in / Sign up buttons; a logged-in player sees "Logged in as {username}" with their stats and a Log out button instead of the name field. Plain DOM in `index.html` style, no routing. |
| D7 (Q7) | **Migrations auto-apply at startup.** `Storage::connect` runs `sqlx::migrate!("./migrations")` after connecting, when `DATABASE_URL` is set; the manual step disappears from README. New file `server/migrations/0002_add_password.sql`, exact SQL: `ALTER TABLE accounts ADD COLUMN password_hash TEXT NOT NULL;` then `ALTER TABLE accounts DROP CONSTRAINT accounts_username_key;` (the default name of 0001's column `UNIQUE`) then `CREATE UNIQUE INDEX accounts_username_lower ON accounts (lower(username));`. `0001` is never edited. Caveat: adding a `NOT NULL` column without default fails on a non-empty table — fine for the throwaway dev databases this has ever run against (ADR-0009); never run it against populated data without a backfill. A failed migrate degrades `db` to `None` with a warning, exactly like a failed connect (D9). |
| D8 (Q8) | **Session tokens in Redis, 30-day sliding TTL.** Key `session:{token}`, value JSON `{"account_id","username","summary"}` (`account_id` a UUID — the `uuid` crate gains its `serde` feature, D14) where `summary` is the `AccountSummary` cached at login/signup; every successful WS join refreshes the TTL (`GET` + `EXPIRE`). The WS path never reads PostgreSQL. |
| D9 (Q9) | **Defaults.** Username 3–20 chars `[A-Za-z0-9_-]`, unique case-insensitively; password min 8 chars; argon2id OWASP params (m=19 MiB, t=2, p=1) via `argon2 = "0.6"`, PHC string in `password_hash`; token 256-bit random (32 bytes from `rand`, hex-encoded 64 chars); two sockets may use one token simultaneously (no kicking); **auth endpoints require both stores** — if `DATABASE_URL` or `REDIS_URL` is unset or its connect failed, signup/login return 503 and the game is fully playable as guests (slice 1 makes `Storage::connect` degrade to no-store with a warning instead of aborting startup); progress-update failure at match end is logged, never fails the match. |
| D10 | **Cached summary is the menu's source of truth.** `Welcome` echoes the session's cached `summary`, which is exactly as fresh as the last login: nothing updates it afterwards (the WS path never reads PG), so the menu's stats are stale until the next login (ADR-0009). The client refreshes its cache from `Welcome.account` and login responses. |
| D11 | **Wire changes (ADR-0002 mirror):** `ClientMessage::Join` gains `#[serde(default)] token: Option<String>` (a JSON `join` without `token` still parses); `ServerMessage::Welcome` gains `#[serde(default)] account: Option<AccountSummary>` — serialized explicitly as `null` when absent and a missing field also parses as `None`, so `welcome_json_shape` (protocol.rs) is updated to expect `"account":null`; new unit variant `ServerMessage::AuthFailed`; `AccountSummary` is a new shared struct. Mirrored by hand in `client/src/net/protocol.ts` (`account: AccountSummary \| null`; `join` gains `token?: string`). `MatchStarted.opponent_name` is unchanged — an account's display name is their username. No new `ClientMessage` variants, so the `clients_cannot_report_hits` guard test needs no new arm. |
| D12 | **Identity plumbing.** `auth::Identity { display_name, account: Option<AccountIdentity> }` where `AccountIdentity { id: Uuid, username: String }`; `auth::guest(name)` unchanged, `auth::account(id, username)` is new. When a valid token joins, `Join.name` is ignored (the logged-in client sends `name: ""`). `Seat` (game's, used by matchmaking) and the match's per-seat `Client` carry `account: Option<AccountIdentity>`; the match also keeps an immutable `accounts: HashMap<Color, AccountIdentity>` snapshot from construction. |
| D13 | **Progress is recorded from the snapshot, not live clients.** `Match::finish` already runs after `remove()` has dropped disconnected players, so it must not read `self.clients` for identities. `finish` computes per-side scores from `GameResult` (`winner: Some` → winner 1 / loser 0; draw → 0.5 / 0.5) and calls `progress::record_result(db, [(account, score); 2])`, spawned so a slow PG never delays `MatchEnded`; errors are `tracing::error!` only. `Storage` is `Clone` (pool + connection are) and reaches matches through the matchmaker: `Matchmaker` gains a `Storage` field — `new(storage)` passes the real one, `with_coin(coin, storage)` takes it for tests (`Storage::none()`, which stays `#[cfg(test)]` since every caller of `none()` is test code) — and `Match::new` receives it with the seats. |
| D14 | **Runtime SQL + store seams.** No `sqlx::query!` macros (they need a database at compile time and would break CI — CI runs no Postgres/Redis); plain `sqlx::query` with binds. The traits' methods are async and must be object-safe: `async-trait = "0.1"` (already in the lockfile via redis) is a direct dependency and both traits carry `#[async_trait::async_trait]`. Two traits, each with a production impl and a `#[cfg(test)]` in-memory impl so CI still exercises the endpoints and the WS join: `SessionStore` (`create`, `account_for_token` refreshing TTL, `delete`; Redis impl in `services/session_tokens.rs` — deliberately not `sessions.rs`, which would collide with a connection **Session**, `gateway/session.rs`) and `AccountStore` with error types that carry the HTTP mapping: `create(username, password) -> Result<(Account, AccountSummary), CreateError>` where `CreateError` is `InvalidUsername \| InvalidPassword \| UsernameTaken` (the sqlx impl maps the unique-violation SQLSTATE 23505 to `UsernameTaken`, which the handler maps to 409; the in-memory impl's HashMap keyed by lowercased username reproduces case-insensitive uniqueness), and `verify_login(username, password) -> Result<(Account, AccountSummary), WrongCredentials>` with a single `WrongCredentials` variant, so unknown user and bad password are indistinguishable (401). `uuid` gains its `serde` feature (D8). `AppState` gains `sessions: Option<Arc<dyn SessionStore>>` and `accounts: Option<Arc<dyn AccountStore>>`. |
| D15 | **Client token cache.** `localStorage["fps-chess-auth"]` (via the existing `keyStorage` wrapper, moved out of `main.ts` into `client/src/game/keyStorage.ts` so pure modules can import it) holds `{token, account}`; written on login/signup, refreshed from `Welcome.account`, cleared on `auth_failed` or logout. When the cache exists, the menu shows the logged-in panel and Play sends `{type:"join", name:"", token}`; otherwise today's name flow is unchanged. The dev server proxies `/api` in `vite.config.ts` next to `/ws`. `client/src/net/auth.ts` takes the fetch implementation as a parameter (defaulting to global `fetch`) so its tests run in node without DOM. |

## Expected behaviours (test cases)

Server (Rust):

- P1. `Join` deserialises with and without `token` (`{"type":"join","name":"x"}` → `token: None`); `Welcome` round-trips with `account: Some`/`None`; `{"type":"auth_failed"}` round-trips; `welcome_json_shape` expects `"account":null`.
- V1. Username validation: `ab` too short; 21 valid characters too long; `bad name`/`josé` bad charset; `ok_Name-1` ok. Password: 7 chars rejected, 8 accepted.
- H1. Argon2: `hash_password` produces a PHC string that `verify_password` accepts; wrong password fails; two hashes of the same password differ (random salt).
- S1. Token: 64 lowercase hex chars, two generated tokens differ.
- S2. `SessionStore` contract via the in-memory test impl (the Redis impl's TTL/EXPIRE behaviour is a manual check with `docker compose up`): `account_for_token` returns the account; unknown token → `None`; `delete` → subsequent `account_for_token` is `None`. Automated (Redis): `redis_session_create_stores_the_payload_and_its_index`, `redis_session_use_slides_both_ttls`, `redis_session_delete_removes_token_and_index_entry` (#80).
- E1. `elo(1200, 1200, 1.0)` → `(1216, 1184)`; `elo(1200, 1200, 0.5)` → unchanged; `elo(1216, 1200, 0.0)` → `(1199, 1217)` (rounding exercised); a loss floors at 0 for a 0-rated account; guest counts as 1200 (`elo(1200, 1200, …)` used for the guest side).
- R1. `progress::scores(result, accounts)` maps a win to `(1.0, 0.0)` per side, a draw to `(0.5, 0.5)`, and drops guests (`None` accounts produce no rows).
- M1. Same-account guard: with seats `[A₁, A₂]` carrying the same `AccountIdentity.id`, A₁ + A₂ alone never pair; when a different account B joins, the matchmaker pairs the front seat (A₁) with B and leaves A₂ queued.
- A1. HTTP against the router via `tower::ServiceExt::oneshot`, with the in-memory `AccountStore` and `SessionStore`: signup 201 returns token + summary; duplicate username (case-differing) 409; bad username/password 400; malformed JSON body → 400 `{error}`; login wrong password 401 with the same body as unknown user; logout 204 and the token then resolves to `None`; logout with missing Authorization header → 204; stores absent → signup/login 503.
- W1. Gateway WS test (real socket, in-memory session store, no PG): `join` with a valid token → `Welcome` carries the cached account; `join` with an unknown token → `auth_failed` and no `Welcome`; `join` with a token when the session store is absent → `auth_failed`; `join` with no token → `Welcome` with `account: None`. (That the seat then queues *as that account* is only observable once progress lands — slice 7.)

Client (Vitest, node):

- T1. `parseAuthResponse`: a well-formed `{token, account}` parses; missing fields / wrong types → a parse error.
- T2. Error mapping: 400 → the server's message, 409 → "Username is taken", 401 → "Wrong username or password", 503 → "Accounts are unavailable", network failure → "Can't reach the server".

Manual (with `docker compose up -d`):

- Signup → menu shows "Logged in as …" → Play → finish a match → log out, log in → stats moved (end-to-end through Postgres + Redis).
- After a match between two logged-in players, `SELECT * FROM progress` shows both rows updated (`matches_played`, winner's `matches_won`, both `rating`s) — the SQL transaction path has no automated test (CI has no Postgres). Automated: `pg_record_result_writes_progress_match_and_duels`, `pg_record_result_stores_draws_and_forfeits` (#60).
- Wrong password and taken username show the mapped messages.
- Expired/cleared token (delete the Redis key) → Play → back at the menu with the expiry note; Play again joins as guest.
- `DATABASE_URL`/`REDIS_URL` unset (or one container stopped) → game runs as guests; signup returns 503.

## Edge cases

- **AuthFailed never queues** (D2): the session state is untouched, so a later guest `Join` on the same socket works — including a token sent while Redis is down, which fails the same way.
- **Token invalidated after joining** (logout elsewhere, Redis expiry mid-match): nothing re-validates the seat and the in-flight match is unaffected — identity came from the construction-time snapshot and the WS path never re-reads Redis (D8/D13). Progress for that match is still recorded.
- **Disconnect before match end**: progress still updates — identities come from the construction-time snapshot, not live clients (D13), so a forfeited account still gets their played/won/rating update.
- **Two sockets, one account** (D9): both play independently; concurrent progress updates serialise on the row lock in one transaction; the two seats can never meet in one match (D3, M1).
- **Draw** (`Stalemate`, `ThreefoldRepetition`, `FiftyMoveRule`, `BareKings`, `DrawAgreement`): both accounts `matches_played += 1`, no `matches_won`, Elo 0.5.
- **`winner: None` with both players gone** (`Flow::End(None)`): nothing to send, nothing to record.
- **PG hiccup at match end**: `MatchEnded` still goes out; the failed progress write is an error log (D9). The cached menu stats mask it until next login.
- **Username casing**: `Neo` blocks `neo` (lower unique index); display keeps the registered casing.
- **Blocked localStorage**: `keyStorage` already tolerates it → the client behaves as a guest (same as today's settings).
- **Server-side sanitising stays**: a hand-edited guest name can't inject markup; account display names come from the validated username.

## Affected files

- `server/migrations/0002_add_password.sql` (new, D7); `server/src/storage/mod.rs` (auto-migrate, `Clone`, degrade-to-no-store on failed connect/migrate).
- `server/Cargo.toml`: `argon2 = "0.6"`, `async-trait = "0.1"`; **sqlx gains features `macros`, `migrate`, `uuid`** (`macros` re-exports `sqlx-macros`, which `sqlx::migrate!` expands to — `migrate` alone uses weak-dep syntax and does NOT pull it, so without `macros` slice 1 does not compile; `uuid` gates `Uuid` bind support); **uuid gains feature `serde`** (D8); `tower = { version = "0.5", features = ["util"] }` as a dev-dependency for `ServiceExt::oneshot` in HTTP tests.
- `server/src/services/auth.rs` (Identity + account), `server/src/services/accounts.rs` (new: validation, argon2, `AccountStore` trait + sqlx impl + in-memory test impl, `Account`/`AccountSummary`/errors), `server/src/services/session_tokens.rs` (new: `SessionStore`, Redis impl, in-memory test impl, token), `server/src/services/progress.rs` (new: `elo`, `scores`, `record_result`).
- `server/src/gateway/auth.rs` (new: handlers), `server/src/gateway/mod.rs` (routes, rejection-to-`{error}` mapping, gateway tests gain store fields), `server/src/gateway/session.rs` (token check, `AuthFailed`, `Welcome.account`).
- `server/src/services/matchmaking.rs` (`Seat.account`, same-account pairing guard M1, `Storage` field / `new(storage)` / `with_coin(coin, storage)`, storage into matches), `server/src/game/mod.rs` (account snapshot, `finish` records progress), `server/src/game/tests.rs` (Seat literals + `Match::new` call sites), `server/src/main.rs` / `AppState` (`sessions`, `accounts`, `Matchmaker::new(storage)`).
- `shared/src/protocol.rs` (D11) ↔ `client/src/net/protocol.ts` (ADR-0002 mirror); `shared/src/protocol.rs` `welcome_json_shape` updated.
- `client/src/game/keyStorage.ts` (new, moved out of `main.ts`), `client/src/net/auth.ts` (new), `client/index.html` (auth panel), `client/src/ui/menu.ts` (logged-in state, handlers), `client/src/main.ts` (token flow, `auth_failed`), `client/vite.config.ts` (`/api` proxy).
- Docs: `GLOSSARY.md` and `docs/adr/0009-*.md` (done with this plan), `README.md` (migration step removed, auth endpoints listed), `docs/architecture/README.md` ("Guest auth stub" line).

## Implementation order

Each slice: tests first, full Rust suites, clippy/fmt, `npm run build`, commit.

1. **Schema**: `0002_add_password.sql`; Cargo.toml (`argon2 = "0.6"`, `async-trait`, sqlx `macros`+`migrate`+`uuid`, uuid `serde`, `tower` dev-dep); auto-migrate in `Storage::connect` (a failed migrate degrades `db` to `None` with a warning, like a failed connect); `#[derive(Clone)] Storage`. Manual check: fresh compose stack boots and applies 0001+0002; with containers stopped the server still boots guest-only. Automated: `pg_migrations_apply_from_empty` (#60).
2. **Wire**: D11 in `shared/src/protocol.rs` + `protocol.ts`, including `welcome_json_shape` expecting `"account":null` (P1). Rust suites + client build green.
3. **Accounts core**: `services/accounts.rs` — validation (V1), argon2 hash/verify (H1), `Account`/`AccountSummary`/`CreateError`/`WrongCredentials`, `AccountStore` trait + sqlx impl (23505 → `UsernameTaken`) + in-memory test impl.
4. **Session tokens**: `services/session_tokens.rs` — token gen (S1), `SessionStore` (async-trait) + Redis impl + in-memory test impl (S2).
5. **HTTP endpoints**: `gateway/auth.rs` + routes + `AppState` store fields + rejection mapping (A1 incl. 503 when either store is missing, 500 on post-validation store failure, logout 204 always).
6. **WS join**: session token check in `session.rs` (W1), `AuthFailed`, `Welcome.account`; identity through `auth.rs` → matchmaking `Seat` (same-account pairing guard M1, matchmaker `Storage`) → match snapshot (D12/D13 plumbing only — no progress writes yet).
7. **Progress**: `services/progress.rs` (`elo` E1, `scores` R1, `record_result`); `Match::finish` records via spawned task; `server/src/game/tests.rs` call sites updated.
8. **Client**: `keyStorage.ts`, `auth.ts` (T1/T2), menu UI + `main.ts` flow + `/api` proxy (D6/D15); `npm test`, `npm run build`; manual loop with compose.
9. **Docs**: README (migrations auto-applied, endpoints), `docs/architecture/README.md` auth line.
