# Plan: Redis integration tests in CI

Issue: #80. Follows [docs/plans/postgres-ci-tests.md](postgres-ci-tests.md) (D1–D3: the skip rule and the CI service) and relies on [GLOSSARY.md](../../GLOSSARY.md) (**Session token**, **Log out everywhere**, **Attempt limit**) and ADR-0009 (session tokens in Redis), ADR-0013 (attempt limits in Redis). No new glossary term, no ADR (test infrastructure).

## Goal

The Redis-backed stores, `RedisAttemptStore` (`services/throttle.rs`) and `RedisSessionStore` (`services/session_tokens.rs`), are tested against a real Redis on every push and pull request. No Redis test stays `#[ignore]`d. Locally `cargo test --workspace` stays Redis-free.

## Out of scope

- Changing any production Redis code. If a test finds a bug, stop and tell the user.
- The Redis pub/sub between server processes (not built).
- Tests through the gateway with a Redis store (the router tests keep the memory stores).

## Decisions

| # | Decision |
|---|---|
| D1 (Q1) | **`TEST_REDIS_URL` turns the tests on**, with the same rule as `TEST_DATABASE_URL`: unset or empty → each test prints `skipped: TEST_REDIS_URL unset` and returns; with `CI` non-empty and no URL → panic `TEST_REDIS_URL must be set in CI`. `skip_or_panic` gains the variable's name: `fn skip_or_panic<'a>(name: &str, url: Option<&'a str>, ci: bool) -> Option<&'a str>`, so both harnesses share it; its messages use the name. Example: `redis://127.0.0.1:6379` against `docker compose up -d`. |
| D2 (Q2) | **Isolation.** `storage::test_db::redis(db: i64) -> Option<redis::aio::MultiplexedConnection>` connects to `TEST_REDIS_URL` with its logical database set to `db` (`IntoConnectionInfo`, then `redis.db = db`, overriding any `/N` in the URL). Tests clone that connection for the store and for raw commands (`EXISTS`, `TTL`, `PTTL`). Every test uses database 0 with random keys (session tokens are random, account ids `Uuid::new_v4()`, attempt keys `throttle:test:<uuid>`), and deletes its own keys at the end: A-tests `DEL` their key; S-tests use fresh `Uuid::new_v4()` accounts and end with `delete_all` for each (which also removes the set). The one `index_existing` test uses database 15, runs `FLUSHDB` first and last, and is the only test on it. A test that panics may leave a few keys behind; they all carry TTLs and expire. |
| D3 (Q4) | **CI**: the `rust` job gains `services.redis` (`redis:7`, port 6379, `--health-cmd "redis-cli ping"`, interval 5 s, timeout 5 s, 20 retries, as the postgres block), and the `cargo test --workspace` step gets `TEST_REDIS_URL: redis://localhost:6379`. |
| D4 (Q5) | **No `#[ignore]`.** The existing `redis_attempt_store_opens_one_window_and_clears` becomes gated tests (A1–A4). Old plans' manual Redis checks get ` Automated: \`<test>\` (#80).` appended, their text kept. |
| D5 | **Test names** start with `redis_` (like `pg_`), so `cargo test -p server redis_` runs them. |

## Expected behaviours (tests)

Harness (`storage/mod.rs`):

- **H1** (postgres-ci-tests H2, extended) `skip_rule_skips_locally_but_panics_in_ci`: its existing assertions pass `"TEST_DATABASE_URL"`; new: `("TEST_REDIS_URL", None, true)` panics with `TEST_REDIS_URL must be set in CI`, and `("TEST_REDIS_URL", Some(""), false)` skips.

Attempt store (`services/throttle.rs`, database 0):

- **A1** `redis_attempt_hit_opens_one_window`: first `hit(key, 60 s)` → count 1, remaining in (58 s, 60 s]; a second `hit(key, 600 s)` → count 2, remaining not above the first (the window is not refreshed); `PTTL key` > 0.
- **A2** `redis_attempt_refund_takes_one_back`: two hits, `refund` → the next hit counts 2; refunding a count of 1 deletes the key (`EXISTS` false).
- **A3** `redis_attempt_refund_of_a_missing_key_creates_nothing`: `refund` on a never-hit key → `EXISTS` false.
- **A4** `redis_attempt_clear_forgets_the_count`: hit, `clear` → `EXISTS` false; the next hit counts 1 with a fresh window.

Session store (`services/session_tokens.rs`, database 0 unless noted):

- **S1** `redis_session_create_stores_the_payload_and_its_index`: `create(payload)` → `account_for_token(token)` = the payload; `TTL session:{token}` within 5 s of 30 days; `SISMEMBER account_sessions:{id} token`.
- **S2** `redis_session_use_slides_both_ttls`: after `EXPIRE session:{token} 60` and `EXPIRE account_sessions:{id} 60`, `account_for_token` → both TTLs back within 5 s of 30 days. An unknown token → `None`.
- **S3** `redis_session_delete_removes_token_and_index_entry`: `delete(token)` → `account_for_token` `None`, `SISMEMBER` false; deleting an unknown token is a no-op.
- **S4** `redis_session_delete_all_revokes_every_token`: three tokens for one account and one for another → `delete_all(account)` → the account's three are gone and its set is empty or absent; the other account's token still works.
- **S5** `redis_session_delete_others_keeps_one`: three tokens → `delete_others(account, keep)` → only `keep` works and the set holds only `keep`.
- **S6** `redis_session_index_existing_indexes_old_tokens` (database 15, `FLUSHDB` first and last): two tokens of account X written the old way (raw `SET session:{t} <serde_json::to_string(&payload_for(X))> EX 3600`, no set entry; `payload_for` is the test module's existing helper) and one token of account Y created through `create` plus one `session:` key whose value is not a payload (`SET session:junk nope`) → `index_existing()` → `Ok(3)` (it counts every valid token it scanned, already indexed or not; the junk one is skipped), and afterwards both old tokens are in X's set and Y's in Y's, and `delete_all(X)` revokes both old tokens.

## Edge cases and errors

- Redis unreachable with `TEST_REDIS_URL` set: the helper panics with the connect error (misconfiguration, not a skip).
- Parallel tests on database 0 never touch each other's keys (random names). S6 alone owns database 15.
- A Redis without `FLUSHDB` permission: not our CI's case; S6 would fail loudly.

## Affected files and interfaces

- `server/src/storage/mod.rs`: `skip_or_panic(name, url, ci)`, `test_db::redis(db)`; H1 updated.
- `server/src/services/throttle.rs`: A1–A4 replace the `#[ignore]`d test.
- `server/src/services/session_tokens.rs`: S1–S6.
- `.github/workflows/ci.yml`: the redis service and env (D3).
- `CLAUDE.md` = `AGENTS.md`: the Tests command notes `TEST_REDIS_URL`; `.env.example`: a commented `TEST_REDIS_URL`.
- Old plans (D4): `accounts.md` S2 (Redis TTL/EXPIRE manual) → S1, S2; `account-settings.md` the restart-indexing manual check → S6, slice 1b "(manual)" → S1–S5; `auth-throttle.md` R1 → A1–A4: its "`#[ignore]`d … CI never runs it" wording is replaced (not appended to), as it would now be false.

## Slices

`server` is a bin crate: each slice adds only what its tests use.

1. **Harness, CI, attempt store**: `skip_or_panic(name, …)`, `redis(db)`, H1, A1–A4 (the `#[ignore]` goes), the CI service, `.env.example`, CLAUDE.md/AGENTS.md.
2. **Session store**: S1–S6.
3. **Docs**: old plans marked.

Each slice runs locally with `docker compose up -d` and `TEST_REDIS_URL=redis://127.0.0.1:6379 cargo test -p server redis_`, and with the variable unset (every `redis_` test skips).
