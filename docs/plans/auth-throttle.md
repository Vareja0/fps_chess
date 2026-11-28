# Plan: Attempt limits on login and signup

Issue: #58. Relies on [GLOSSARY.md](../../GLOSSARY.md) (**Attempt limit**, **Username**, **Session token**, **Account**) and [ADR-0013](../adr/0013-auth-attempt-limits.md) (fixed windows in Redis, username lockout accepted, fail open, trusted proxies). ADR-0009 (accounts, Redis sessions) is unchanged.

## Goal

Limit how fast anyone can guess passwords or create accounts. `POST /api/auth/login` and `POST /api/auth/signup` count attempts in Redis per client IP and per username. Past a limit they answer `429 {"error":"too many attempts"}` with `Retry-After`, and the login card says "Too many attempts, try again in N min".

## Out of scope

- `POST /api/me/password` and `DELETE /api/me` (they check the current password, but need a valid session token first).
- Sliding windows, CAPTCHAs, email alerts, admin unlocks, per-account exponential backoff.
- Throttling the WebSocket, `GET` endpoints or logout.
- Choosing the production proxy's address: the deploy sets `TRUSTED_PROXIES` (D9).

## Decisions

| # | Decision |
|---|---|
| D1 (Q1) | **Fixed windows.** Each counter is one Redis key. The window opens on the key's first increment (TTL set then, never refreshed) and ends when the key expires. `Retry-After` is the key's remaining TTL. A 2× burst across a window boundary is accepted. |
| D2 (Q2) | **Three limits.** `login_user`: 10 per lowercased username per 15 min. `login_ip`: 30 login attempts per client IP per 15 min. `signup_ip`: 5 signups per client IP per hour. Constants in one place (`services/throttle.rs`). |
| D3 (Q3) | **`login_ip` counts every well-formed login attempt**, success or failure. Malformed JSON (400) and a 503 because the stores are missing are not counted (they are answered before counting). |
| D4 (Q4) | **`signup_ip` counts created accounts and `username is taken` (409).** Invalid username/password (400) and a failed creation (500) are refunded (D7). Between the increment and the refund a concurrent signup from the same IP can see the higher count and be refused: accepted. A refund that brings the count to 0 deletes the key, so the next signup opens a fresh window: accepted. |
| D5 (Q5) | **A locked username refuses the correct password too.** While `login_user` is over its limit, every login for that username is a 429 until the window ends. A **successful login clears** the username's counter (deletes the key); it does not clear `login_ip`. |
| D6 (Q6) | **Usernames are keyed lowercased and bounded** (login is case-insensitive). Unknown usernames are counted and refused exactly like existing ones, so a 429 never reveals whether an account exists. The username is not validated before counting: the key is `str::to_lowercase()` of it, cut after lowercasing to its first 32 `char`s (not bytes) (a real **Username** is at most 20 ASCII characters, so no two real accounts share a key; this bounds the key size whatever the body sends). |
| D7 (Q7) | **Count first, then decide, before any password hashing.** Each request `INCR`s every counter that applies to it (opening the window with its TTL on the first hit), then is refused if any counter now exceeds its max. Atomic, so concurrent requests cannot all pass a check-then-record gap. A refused request has incremented too, but the TTL is never refreshed, so refusing never extends the wait (this is what "a 429 does not count" means here). `Retry-After` is the longest remaining TTL among the counters over their limit, in whole seconds rounded up, at least 1. For login, the username counter is incremented on every attempt and cleared on success, so it equals the failures since the last success. A refund (D4) is a `DECR` of a counter incremented by the same request. Every applicable counter is incremented even when another one refuses (so a refused-by-IP login still counts against the username: it changes nothing an attacker could not already do with 10 attempts). |
| D8 (Q8) | **Fail open, per counter.** A counter whose `hit` errors is skipped (as if under its limit) and the others still decide; a failed refund or clear is skipped. Each error logs a warning. |
| D9 (Q9, Q10) | **Client IP.** `TRUSTED_PROXIES`: comma-separated IPs or CIDRs (v4 and v6), empty/unset by default; a malformed entry is a startup error. If the TCP peer is in that set, the client IP is found by reading `X-Forwarded-For` (all header values, comma-joined) right to left, skipping trusted entries; the first untrusted entry is the client. If the header is missing, the client is the peer. If an entry does not parse as a bare IP (`1.2.3.4:5678`, `[::1]` and garbage all do not), the walk stops and the client is the peer. If every entry is trusted, the client is the leftmost entry. (The proxy appends the real client rightmost, so attacker-written entries to its left are never reached.) If the peer is not trusted, `X-Forwarded-For` is ignored and the peer is the client. `docker-compose.prod.yml` passes `TRUSTED_PROXIES` from `.env.prod`; `.env.prod.example` and the README document it (example `172.16.0.0/12` for a host proxy reaching the container through the Docker bridge). |
| D10 | **IP keys.** An IPv4-mapped IPv6 address counts as its IPv4 address, everywhere: the peer and every `X-Forwarded-For` entry are canonicalised (`IpAddr::to_canonical`) before the trust test and before keying. IPv6 addresses are keyed by their /64 prefix; IPv4 by the full address. Key names: `throttle:login_user:{username}`, `throttle:login_ip:{ip}`, `throttle:signup_ip:{ip}`. |
| D11 | **No peer address, no IP limits.** When the request carries no `ConnectInfo` (only router tests built with `oneshot`), the per-IP limits are skipped; the username limit still applies. The real server always serves with connect info. |
| D12 (Q11) | **Client text.** On 429 the login card and the signup card (both through `authenticate`) show "Too many attempts, try again in N min", N = ceil(`Retry-After` / 60), minimum 1. A missing or non-numeric `Retry-After` shows "Too many attempts, try again later". |
| D13 | **Throttle is optional like the other stores.** `AppState.throttle: Option<Throttle>`, built from Redis at startup (with `TRUSTED_PROXIES` from `Config`); `None` without Redis (auth already answers 503 then) and in existing tests, which keep their behaviour. Behind a seam: trait `AttemptStore` with a Redis impl and an in-memory impl. The memory impl is `#[cfg(test)]` (like `MemorySessionStore`): a `Mutex` over a manual clock (a `Duration` that only `advance(d)` moves) and a `HashMap<key, (count, expires_at)>`; an expired entry is treated as absent on every call (lazy expiry). Tests move windows with `advance`, never with paused tokio time (password hashing runs on `spawn_blocking`), so every test is deterministic and may use any runtime flavour. It also has a test accessor `keys()` (T16). A failing test impl (`#[cfg(test)]`) covers fail open. Errors are a unit `StoreUnavailable`, like `SessionUnavailable`. |
| D14 | **Redis atomicity.** `hit` is one Lua script: `INCR`; if `PTTL` < 0 (no TTL), `PEXPIRE` the window; return the count and `PTTL`. `refund` is one Lua script: if the key exists, `DECR`, and `DEL` it when the result is ≤ 0. `clear` is `DEL`. So no key is ever left without a TTL. A returned TTL ≤ 0 (should not happen) is taken as the full window. |
| D15 | **Response shape.** `429`, body `{"error":"too many attempts"}`, header `Retry-After: <seconds>`. Same for login and signup. The handlers' return type becomes `axum::response::Response` for every branch. |
| D16 | **Names.** "Throttle" (`services/throttle.rs`, `AppState.throttle`) is the code name of the **Attempt limit** mechanism; prose says attempt limit. A counter's **window** is the fixed period it counts in. |

## Expected behaviours (tests)

Server, through the router with the in-memory account, session and attempt stores (`services/throttle.rs` and `gateway/auth.rs` tests; windows moved with `MemoryAttemptStore::advance`; the `app` helper in `auth.rs` tests takes an optional throttle and the request helper an optional peer):

- **T1** 10 wrong-password logins for `alice` → each 401; the 11th, with the right password, → 429, body `{"error":"too many attempts"}`, `Retry-After` between 1 and 900.
- **T2** Same as T1, then advance past 15 min → the right password → 200.
- **T3** 9 wrong logins, 1 right login (200), then 10 more wrong → all 401 (success cleared the count; without the clear the 11th attempt overall would be 429); the next → 429.
- **T4** Username keys are lowercased: 10 wrong logins as `Alice` → login as `ALICE` → 429.
- **T5** Unknown username: 10 logins for `nobody` → 401; the 11th → 429 (same as an existing account).
- **T6** `login_ip`: 30 logins from 10.0.0.1 across different usernames → none 429 (from the IP limit); the 31st → 429; a login from 10.0.0.2 → not 429.
- **T7** From one IP, 40 login bodies that are malformed JSON or miss `password` → 400 each; then a well-formed login → not 429.
- **T8** `signup_ip`: 5 signups from one IP (mix of 201 and 409) → as usual; the 6th → 429 with `Retry-After` ≤ 3600; after advancing 1 h → 201.
- **T9** Signups with an invalid username or short password (400) from one IP, 10 times → then 5 valid signups → 201 each (400s refunded).
- **T10** When several limits are exceeded, `Retry-After` is the longest remaining: from 10.0.0.1, 30 logins with distinct usernames (IP window opens at t=0); `advance(5 min)`; 10 wrong logins for `bob` from 10.0.0.1 too (all 429 by IP, but `bob` counted: its window opens at t=5 min); the next login for `bob` from 10.0.0.1 → 429 with `Retry-After` ≈ 900 (bob's), not ≈ 600 (the IP's).
- **T11** Refused attempts never extend the window: 11 wrong logins, advance 14 min, 20 more attempts (429), advance 1 min + 1 s → right password → 200.
- **T12** Concurrency (`multi_thread` runtime, no `ConnectInfo` so only the username counter): 20 concurrent wrong logins for one username → exactly 10 answered 401, the rest 429.
- **T16** A login whose username is 1 MB long → 401; the memory store's only key is `throttle:login_user:` followed by 32 `char`s.
- **S1** Real socket (`gateway/mod.rs`, `serve` on a free port with a memory throttle): 30 logins with different usernames → no 429; the 31st → 429. Proves the served app supplies the peer address.
- **T13** Fail open: an `AttemptStore` that always errors → login and signup behave as without throttling.
- **T14** Without `ConnectInfo` the IP limits are skipped (40 logins with different usernames → no 429); the username limit still applies.
- **T15** Stores missing (no accounts/sessions) → 503 as today, nothing counted.

Client IP (`client_ip` pure function tests):

- **C1** Peer untrusted, `X-Forwarded-For: 1.2.3.4` → peer.
- **C2** Peer trusted, `X-Forwarded-For: 1.2.3.4` → 1.2.3.4.
- **C3** Peer trusted, `X-Forwarded-For: 6.6.6.6, 1.2.3.4` (client spoofed the first) → 1.2.3.4.
- **C4** Peer trusted, `X-Forwarded-For: 1.2.3.4, 10.0.0.5` with 10.0.0.0/8 trusted → 1.2.3.4.
- **C5** Peer trusted, header missing → peer.
- **C6** Peer trusted, `X-Forwarded-For: 1.2.3.4, garbage` → peer (walk stops at the unparsable entry).
- **C6b** Peer trusted, 10.0.0.0/8 trusted, `X-Forwarded-For: garbage, 10.0.0.5` → peer; `1.2.3.4:5678` → peer.
- **C7** Two `X-Forwarded-For` header lines are read as one comma-joined list.
- **C8b** Peer `::ffff:10.0.0.5` with 10.0.0.0/8 trusted, `X-Forwarded-For: 1.2.3.4` → 1.2.3.4.
- **C8** Key form: `::ffff:1.2.3.4` → `1.2.3.4`; `2001:db8::1` and `2001:db8::2` → same key (`2001:db8::/64`); `2001:db8:0:1::1` → different key.
- **C9** `TRUSTED_PROXIES` parsing: `""` → empty; `"10.0.0.1, 172.16.0.0/12,::1"` → three entries; `"10.0.0.300"` or `"10.0.0.0/33"` → error.

Redis store:

- **R1** `RedisAttemptStore`, `#[ignore]`d (CI has no Redis; run with `REDIS_URL=redis://127.0.0.1:6379 cargo test -p server -- --ignored redis_attempt` against `docker compose up -d`). The Lua scripts are only exercised here, so the implementer runs it locally before committing slices 1 and 3; CI never runs it: first `hit` opens a window with TTL ≈ window; a second `hit` does not refresh it; `refund` decrements; `clear` deletes; `refund` on a missing key creates nothing.

Client (`client/src/net/auth.test.ts`):

- **F1** `authErrorText(429, body, "120")` → "Too many attempts, try again in 2 min"; `"61"` → "2 min"; `"1"` → "1 min"; `"0"` → "1 min".
- **F2** `authErrorText(429, body, null)` and `"soon"` → "Too many attempts, try again later".
- **F3** `authenticate` passes the response's `Retry-After` through (fake fetch returning 429 with the header → that text).
- **F4** Other statuses unchanged (existing tests).

## Edge cases and errors

- Redis error mid-request: fail open (D8); a failed refund or clear is only logged.
- Body over the JSON limit / wrong content type: axum's rejection → 400 before counting (D3).
- Very long username in a login: the key is bounded (D6). Signup does not key on the username.
- Clock: windows are Redis TTLs, so server restarts do not reset them.
- A request with both a locked username and a locked IP: `Retry-After` = the longer (D7).

## Affected files and interfaces

- New `server/src/services/throttle.rs`:
  - `pub struct Limit { max: u32, window: Duration }`; consts `LOGIN_USER`, `LOGIN_IP`, `SIGNUP_IP`.
  - `#[async_trait] pub trait AttemptStore { async fn hit(&self, key: &str, window: Duration) -> Result<(u32, Duration), StoreError>; async fn refund(&self, key: &str) -> Result<(), StoreError>; async fn clear(&self, key: &str) -> Result<(), StoreError>; }` (`hit` returns the count after incrementing and the remaining TTL).
  - `RedisAttemptStore` (the Lua scripts of D14), `#[cfg(test)] MemoryAttemptStore` (D13).
  - `pub struct Throttle { store: Arc<dyn AttemptStore>, trusted: Vec<IpNet> }` with `client_key(peer: Option<SocketAddr>, headers) -> Option<String>` (= `ip_key(client_ip(..))`; `None` when there is no peer, D11) and `attempt(&self, counters: &[(String, Limit)]) -> Result<(), Duration>` (Err = refused, the Retry-After), `refund`, `clear`.
  - `pub fn parse_trusted(text: &str) -> anyhow::Result<Vec<IpNet>>`, `pub fn client_ip(peer, trusted, headers) -> IpAddr`, `pub fn ip_key(ip) -> String`.
- `server/Cargo.toml`: add `ipnet = "2"`.
- `server/src/config.rs`: `trusted_proxies: Vec<IpNet>` from `TRUSTED_PROXIES`.
- `server/src/main.rs`: `AppState.throttle`; build it from Redis.
- `server/src/gateway/mod.rs`: `serve` uses `into_make_service_with_connect_info::<SocketAddr>()`.
- `server/src/gateway/auth.rs`: login and signup take headers and the optional peer. The peer's only source is the `ConnectInfo<SocketAddr>` request extension (absent → `None`); router tests insert it with `req.extensions_mut().insert(ConnectInfo(addr))` in their request helper, the real server through `into_make_service_with_connect_info`. Order in both handlers: parse body (400) → check stores (503) → count (429) → verify/create. A refused (429) signup is never refunded.
- Every test that builds `AppState` gains `throttle: None`.
- `client/src/net/auth.ts`: `authErrorText(status, body, retryAfter: string | null = null)`; `authenticate` passes `res.headers.get("retry-after")`.
- Docs: `docker-compose.prod.yml` (`TRUSTED_PROXIES: ${TRUSTED_PROXIES:-}`), `.env.prod.example`, `README.md` (production section), `docs/architecture/README.md` (gateway row), `CLAUDE.md` and `AGENTS.md` (same sentence).

## Slices

Each slice builds and passes `clippy -D warnings` on its own: `server` is a bin crate, so a slice adds only items it uses (no `#[allow(dead_code)]`).

1. **Username limit on login**: `AttemptStore` with `hit` and `clear` only (memory + Redis, D14), `StoreUnavailable`, `Limit` and `LOGIN_USER` only, `Throttle` (`new`, `attempt`, `clear`) without IPs, `AppState.throttle` (`None` in every test state; `main.rs` builds it from Redis with no trusted proxies), login D5–D7 for `login_user`: T1–T5, T11–T13, T15, T16, R1.
2. **Client IP and `login_ip`**: `LOGIN_IP`, `ipnet`, `parse_trusted`, `client_ip`, `ip_key`, `Config.trusted_proxies` (passed into `Throttle` in `main.rs`), `serve` with connect info, login's IP counter: C1–C9, T6, T7, T10, T14, S1.
3. **Signup limit**: `SIGNUP_IP`, `refund` (store + `Throttle`, both impls, D14's refund script; R1 extended): T8, T9.
4. **Client text**: F1–F4.
5. **Docs**: compose `TRUSTED_PROXIES` passthrough, `.env.prod.example` (with a comment that unset behind a proxy puts every player in one bucket), README production section, architecture gateway row, `CLAUDE.md` and `AGENTS.md` (identical sentence).
