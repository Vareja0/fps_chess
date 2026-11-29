# Plan: account settings — change password, log out everywhere, delete account

Issue: #65. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Account**, **Session token**, **Log out everywhere**,
**Account deletion**, **Profile page**, **Progress**, **Match history**), [ADR-0009](../adr/0009-accounts-password-login-redis-sessions.md)
(opaque Redis tokens, revocable by deletion), [plan accounts](accounts.md) (D1 errors, D8 tokens, D14 store seams),
[plan player-hub](player-hub.md) (`/api/me` check order), [plan client-flow](client-flow.md). No new ADR: the
per-account token set is an index next to ADR-0009's tokens, cheap to change.

## Goal

A logged-in player can change their password (other devices are logged out), log out on every device, and delete
their account, from the **Profile page**.

## Out of scope (D8)

Throttling password attempts (#58; the new routes also verify passwords and should be covered by it), password recovery or email, a per-device session list, renaming the username,
any WebSocket/protocol change.

## Decisions

| # | Decision |
|---|---|
| D1 (Q1) | **UI:** an **Account settings** section at the bottom of the Profile page (accounts only) with three cards: Change password (current, new, repeat new, button), Log out everywhere (button), Delete account (password, red button that needs a second click within 3 s: label `Confirm delete?`, then reverts; copies the timing of Resign in `client/src/ui/hud.ts` (`RESIGN_CONFIRM_MS` = 3000) as a local constant in `menu.ts`; the armed state is dropped when the page changes or the form goes busy; DOM-local, checked by hand). The section is "a section of the Profile page", not a domain term. |
| D2 (Q2) | **Routes** (Bearer token as `/api/me`): `POST /api/me/password` body `{"current": string, "new": string}` → 204; `POST /api/me/logout-all` (no body) → 204; `DELETE /api/me` body `{"password": string}` → 204. Check order for each: (1) account or session store missing → 503 `{"error":"accounts are unavailable"}`; (2) no / unknown token, or the token's account no longer exists → 401 `{"error":"not logged in"}`; (3) body rejected → 400 `{"error":"bad request: …"}`: **every** `JsonRejection` (bad syntax, missing field, missing or wrong `content-type`) maps to 400, as `signup` in `gateway/auth.rs` does, checked after 1 and 2; skipped for logout-all (no body); (4) wrong password (`current` / `password`) → 403 `{"error":"wrong password"}`; (5) `new` breaks `check_password` → 400 `{"error":"password must be 8-128 characters"}` (signup's text); (6) store failure → 503 `{"error":"accounts are unavailable"}`. Token-revocation failure after the account change, per route: password → 500 `{"error":"password changed, but other devices could not be logged out"}` (D3); logout-all → 503 `accounts are unavailable` (D5); delete → 204, logged (D6). A failing account store answers 503 before any token is touched. |
| D3 (Q3) | **Change password:** verifies `current` (argon2, as login), then `check_password(new)`, then stores the new hash. `new == current` is allowed. Then every **other** token of the account is revoked; the calling token stays valid. If the hash is stored but the revocation fails → 500 `{"error":"password changed, but other devices could not be logged out"}`. Client: `new` and repeat must match (`Passwords don't match`, no request) and be 8–128 characters (`Password must be 8-128 characters`, no request). |
| D4 (Q4) | **Token index:** Redis set `account_sessions:{account_id}` holding the account's tokens. `create` writes the token (`SET EX`), adds it to the set (`SADD`) and sets the set's TTL to `SESSION_TTL` in **one** `MULTI`/`EXEC` (`redis::pipe().atomic()`): either all happen or none, and on failure `create` returns `SessionUnavailable` (no token handed out, none left unindexed); `account_for_token` refreshes the set's TTL along with the token's (so a used token never outlives its set); `delete(token)` (the existing logout) does `GET session:{token}` → `SREM` from its account's set → `DEL`; a missing payload means nothing to unindex (a stale member is cleaned by the read-time filter). `create` also drops the set's expired members (bounded anyway by the logins of 30 days). Reading a set drops members whose `session:{token}` key no longer exists. **Backfill:** at startup (Redis configured) `RedisSessionStore::index_existing()` scans `session:*` (`SCAN … COUNT 100`), reads each payload and adds the token to its account's set with the TTL; idempotent; **awaited in `main.rs` before the listener starts serving**, so no request runs during the scan. A failure is logged and the server starts anyway; tokens the partial scan missed stay out of reach of log-out-everywhere until they expire (accepted, logged). Assumed: one server instance, deployed stop-then-start (the production compose runs one), so no old instance creates un-indexed tokens after the scan. Reading a set (`delete_all`, `delete_others`) filters members whose `session:{token}` key is gone and `SREM`s them. `delete_all` deletes the members' keys, then the set key last; a token created between its `SMEMBERS` and the end survives (accepted race). `delete_others` leaves the set holding only `keep`. The Redis impl and its TTL behaviour are checked by hand (no Redis in CI): after a login, `TTL account_sessions:{id}` ≈ `TTL session:{token}`; using the token refreshes both. |
| D5 (Q5) | **Log out everywhere** deletes every token of the account (the caller's too) and the set. Client: guest menu with note `Logged out everywhere`. A match running elsewhere goes on (tokens are only checked at `join`). Revocation failure → 503. |
| D6 (Q6) | **Delete account:** verifies `password`; deletes the `accounts` row (progress cascades; `matches` keep their names, `ON DELETE SET NULL`); then revokes every token. If the account is deleted but the revocation fails → still 204 (logged): the leftover tokens answer 401 on `/api/me` and the three new routes (their account is gone); the history routes only check the token, so they answer an empty list / 404 (no matches of that account remain linked). Accepted gap: such a token (or one from a login racing the delete) can still `join` a match as a ghost account from its cached `SessionPayload` until it expires; the match write then treats it as a guest (D7). A match already running when the account is deleted goes on unchanged for both players (the seat keeps its cached summary); only its final write changes (D7). The username is free at once. Client: guest menu with note `Account deleted`. |
| D7 (Q7) | **Deleted during a match:** `record_result` first reads which of the match's account ids still exist, locking them: `SELECT id FROM accounts WHERE id = ANY($1) FOR KEY SHARE` in the transaction (a concurrent `DELETE FROM accounts` waits for the match transaction, so the later `matches` insert cannot fail its foreign key). A side whose account is gone is treated as a guest for the whole write: rated as `GUEST` (intended: the survivor is rated against 1200/350, not the deleted player's last rating; no progress row touched), history columns `NULL` for its account and ratings, name kept. The opponent is rated and recorded as usual. If no account is left (both deleted), nothing is written (no progress, no `matches`/`duels` rows), as for a guest-only match today; the transaction is rolled back. Pure part: `progress::drop_deleted(sides, existing) -> [Side; 2]`, called inside the transaction right after the locking read and before any rating or write. |
| D8 (Q8) | Out of scope as above. |
| D9 | **Store seams.** (Password checks run in `verify_blocking`/`hash_blocking`, off the async threads, as login.) `AccountStore` gains `change_password(id, current, new) -> Result<(), PasswordChangeError>` and `delete(id, password) -> Result<(), DeleteError>`; `PasswordChangeError { NoAccount, WrongPassword, InvalidPassword, Unavailable }`, `DeleteError { NoAccount, WrongPassword, Unavailable }` (checked in that order). Pg: `SELECT password_hash FROM accounts WHERE id = $1`, `verify_blocking`, then `UPDATE accounts SET password_hash = $new WHERE id = $1 AND password_hash = $old` / `DELETE FROM accounts WHERE id = $1 AND password_hash = $old`; zero rows → `WrongPassword` (a concurrent change won; no read-then-write race). `SessionStore` gains `delete_all(account) -> Result<(), SessionUnavailable>` and `delete_others(account, keep: &str) -> Result<(), SessionUnavailable>`; `MemorySessionStore` keeps the same per-account index and gains a `fail_revocation` switch for tests. |
| D10 | **Gateway:** a new `gateway/account.rs` with the three routes, sharing a `caller(state, headers)` helper (steps 1–2, incl. the account-exists check via `AccountStore::profile(id)` → `None` = 401). |
| D11 | **Client net:** `client/src/net/account.ts`: `changePassword(token, current, next, fetchImpl)`, `logoutAll(token, fetchImpl)`, `deleteAccount(token, password, fetchImpl)` → `AccountActionResult = {ok: true} \| {ok: false, expired: true} \| {ok: false, expired: false, error}`; never throw. Errors: 401 → expired; 403 → `Wrong password`; 400 → `Password must be 8-128 characters`; 500 on password → `Password changed, but other devices could not be logged out`; 503 → `Accounts are unavailable`; network → `Can't reach the server`; other → `Something went wrong`. |
| D12 | **Client flow:** event `{type:"accountAction"; action}` with `action = {kind:"password"; current; next; repeat} \| {kind:"logoutAll"} \| {kind:"delete"; password}`; accepted only in the menu stage on the Profile page, logged in, not busy → command `{type:"account"; token; action}` and `FlowView.accountForm = {busy: true, error: "", done: ""}`. Answer event `{type:"accountAnswered"; token; kind; result}`, ignored unless `token` is the current login's. `ok` + `password` → `{busy:false, error:"", done:"Password changed"}`. `ok` + `logoutAll` / `delete` → logged out like an expired login (the `persist` command with key `auth`, value `null`) (leave a queue, guest menu) with the note `Logged out everywhere` / `Account deleted`. `expired` → the existing expired path (`Login expired — play as guest`). The answer is honoured wherever the player is by then (the action is only *sent* from Profile, but they may have moved on, e.g. Play → Enter arena): ok logoutAll/delete follow `expired(true)`'s branches with their own note (queued → leave the queue and guest menu; on Home/Profile/History → guest menu; elsewhere → only the logout); an ok password off the Profile page just sets `accountForm` (unseen; the next Profile open resets it). Error → `{busy:false, error, done:""}`. Opening the Profile page resets `accountForm` to `{busy:false, error:"", done:""}`; `menu.ts` clears the password fields when `done` becomes non-empty and on page open. The client-side checks are `accountActionError(action)` in `clientFlow.ts`: an empty `current` (password) or `password` (delete) → `Enter your password`; then D3's mismatch and length checks; a failing check sets `error` without a command. The client only sends well-formed bodies, so a 400 always means the new password's length (D11). |

## Expected behaviours (tests)

Server, sessions (`session_tokens.rs`, memory store):

- S1: two tokens for account A, one for B; `delete_all(A)` → both A tokens gone, B's still valid.
- S2: `delete_others(A, keep)` → only `keep` left for A (still valid, and `delete_all(A)` afterwards revokes it); B untouched.
- S3: `delete(token)` then `delete_all(A)` → no error, the other A token gone; the logout route (`POST /api/auth/logout`) unindexes too: after it, `delete_others(A, other)` leaves exactly `other`.
- S4: `delete_all` for an account with no tokens → `Ok`.

Server, accounts (`accounts.rs`, memory store; Pg by hand):

- A1: `change_password(id, right, "newpass12")` → Ok; login with the old password fails, with the new one succeeds.
- A2: wrong current → `WrongPassword` (hash unchanged); right current + `"short"` → `InvalidPassword`; unknown id → `NoAccount`; wrong current + short new → `WrongPassword` (order).
- A3: `delete(id, right)` → Ok; login fails, `profile(id)` → `None`, signup with the same name (any case) succeeds; wrong password → `WrongPassword`, account kept; unknown id → `NoAccount`.

Server, routes (`gateway/account.rs`, memory stores):

- E1: password change → 204; the calling token still works on `/api/me` (its payload still resolves), the account's other token → 401; new password logs in.
- E2: logout-all → 204; both tokens → 401.
- E3: delete → 204; tokens → 401; login → 401; signup with the name → 201.
- E4: for each route: no stores / one store missing → 503 (before auth); no token, unknown token, token of a deleted account → 401; bad JSON, a missing field, and no `content-type` (password, delete) → 400 `bad request: …`; wrong password → 403 `{"error":"wrong password"}`; short new → 400 with the signup text; failing account store → 503.
- E5: a failing account store on each route → 503 and the account's tokens all still valid. Password change with `fail_revocation` → 500 `password changed, …`, and the new password works; logout-all with it → 503; delete with it → 204 and the account is gone.

Server, match write (`progress.rs`):

- P1: `drop_deleted([A, B], {B})` → `[guest, B]` (scores kept); both existing → unchanged; `drop_deleted([A, B], {})` → two guests; guests stay guests.
- Manual (Postgres): a match whose white account is deleted before it ends → the `matches` row is written with `white_account NULL`, the white name, NULL white ratings; black's progress and rating updated. Automated: `pg_record_result_writes_a_deleted_account_as_a_guest` (#60).
- Manual (Postgres, concurrency): open a `psql` transaction holding `SELECT id FROM accounts WHERE id = $A FOR KEY SHARE`, run the delete route in parallel → it waits until the transaction ends. Automated: `pg_account_deletion_waits_for_a_recording_match` (#60).
- Manual (Redis): with tokens created before this change, restart → `account_sessions:{id}` lists them; logout-all removes them. Automated: `redis_session_index_existing_indexes_old_tokens`, `redis_session_delete_all_revokes_every_token` (#80).

Client (`client/src/net/account.test.ts`, `client/src/game/clientFlow.test.ts`):

- C1: each call hits its method and path (`POST /api/me/password` with `{"current","new"}`, `POST /api/me/logout-all`, `DELETE /api/me` with `{"password"}`), `authorization: Bearer`, `content-type: application/json` when there is a body; 204 → ok; the D11 error mapping per status, network failure.
- C2: `accountAction` on Profile → one `account` command, `accountForm.busy`; a second action while busy → ignored; off the Profile page, logged out or not in the menu stage → ignored.
- C3: empty current password, or empty delete password → `Enter your password`, no command; password mismatch → error `Passwords don't match`, no command; new of 7 characters → `Password must be 8-128 characters`, no command.
- C4: ok password → `done: "Password changed"`, still logged in.
- C5: ok logoutAll → `{type:"persist", key:"auth", value:null}`, guest menu, note `Logged out everywhere`; ok delete → note `Account deleted`; the answer arriving after the player queued (pressed on Profile, then Play → Enter arena with the join sent) → `leave_queue` sent, guest menu with the note; arriving on Settings → logged out, still on Settings; arriving in a match (`inMatch`) → only the `persist` of `auth` null, the stage and the match untouched.
- C6: expired → the expired path; an error → `error` text, not busy; an answer for an old token → ignored.
- C7: reopening Profile resets `accountForm`.

Manual (dev stack): the three cards on Profile; delete's second click within 3 s; change password in browser 1, then in browser 2 open Home or Profile (both fetch `/api/me`) → logged out with the expired note (a match already running there is unaffected); the delete call (a `DELETE` with a body) through the Vite proxy (dev profile) and through the Docker app profile; logout-all; delete → guest menu, name reusable.

## Affected files and interfaces

- `server/src/services/session_tokens.rs`: index set, `delete_all`, `delete_others`, `index_existing` (Redis), memory store index + `fail_revocation`.
- `server/src/services/accounts.rs`: `change_password`, `delete`, the two error enums, Pg + memory impls (`FailingAccountStore` too).
- `server/src/services/progress.rs`: `drop_deleted`, existence query in `record_result`.
- `server/src/gateway/account.rs` (new), `gateway/mod.rs` (merge routes), `server/src/main.rs` (backfill at startup).
- `client/src/net/account.ts` (+ test), `client/src/game/clientFlow.ts` (+ test), `client/src/main.ts` (command), `client/src/ui/menu.ts`, `client/index.html` (Account section, theme variables only).
- `docs/architecture/README.md`: the Services row names the `/api/me` account routes and the token index.
- `GLOSSARY.md` (**Log out everywhere**, **Account deletion**: done), `CLAUDE.md` + `AGENTS.md` (identical: current-code line names the routes).

## Slices

Slices 1b, 1c, 2 (Pg impls) and 3 (the locking query) are checked by the manual list above before the branch merges.


1a. Sessions: trait + memory index, `delete_all` / `delete_others` (S1–S4).
1b. Sessions: Redis impl (atomic `create`, index, refresh, `delete_all`/`delete_others`) (manual). Automated: the `redis_session_` tests (#80).
1c. Sessions: `index_existing` + awaited startup call (manual).
2. Accounts: `change_password` (A1, A2), then `delete` (A3); Pg impls (manual).
3. Match write: `drop_deleted` (P1) + `record_result` locking query (manual) — before any delete route ships.
4a. Routes: logout-all and password (E1, E2, E4, E5 for these).
4b. Route: delete (E3, E4, E5 for it).
5. Client net (C1).
6a. Client flow: checks (C3).
6b. Client flow: command and answers (C2, C4, C6, C7).
6c. Client flow: logout-all and delete transitions (C5).
7a. Adapter (`main.ts` command → net → answer event).
7b. DOM + CSS (`menu.ts`, `index.html`); build; manual.
8. Docs (CLAUDE.md, AGENTS.md, architecture README).
