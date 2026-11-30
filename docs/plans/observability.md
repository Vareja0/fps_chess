# Plan: server metrics and client error reports

Issue: #71. Glossary: **Metrics**, **Client error report**, **Report limit**. ADR: [ADR-0016](../adr/0016-metrics-on-a-private-listener.md).

## Goal

See how the live server is doing (Prometheus metrics on a private listener, an optional collector in the production
stack) and learn about errors players hit (a browser hook that sends a trimmed **Client error report**, logged by the
server under a rate limit), with a short doc on reading both.

## Out of scope

- Grafana, dashboards, alerting (no alert rules ship), log shipping.
- Per-request HTTP metrics, latency histograms, tick timings.
- Any player-identifying data in reports (user agent, name, account, query string).
- Metrics in the client.

## Decisions

| # | Decision |
|---|---|
| D1 (Q1) | Metrics are served on their own listener, `METRICS_ADDR` (e.g. `0.0.0.0:9100`), `GET /metrics` only (anything else 404). Unset or empty = no metrics listener. The game port never serves `/metrics` (the static fallback only serves files). In `docker-compose.prod.yml` the app gets `METRICS_ADDR: 0.0.0.0:9100` and that port is not published: only containers on the stack's network reach it. `Config` parses `METRICS_ADDR` as a `SocketAddr` (junk → a startup error from `Config::from_env`); a bind failure (port taken, the same as `BIND_ADDR`) is a startup error from `main`. The seam is `gateway::metrics_router(Arc<AppState>) -> Router` (it reads `metrics` and, from slice 2, the matchmaker's queue lengths); `main` serves it on its own task, and a failure of that task after startup is logged and never stops the game server. |
| D2 (Q2) | An optional `prometheus` service (`prom/prometheus`, profile `metrics`) in `docker-compose.prod.yml`: config file `deploy/prometheus.yml` (scrape `app:9100` every 15 s, job `fps-chess`), `--storage.tsdb.retention.time=15d`, a `promdata` volume, UI on `127.0.0.1:${PROMETHEUS_PORT:-9090}` only. Started with `--profile metrics`. |
| D3 (Q3) | The `prometheus-client` crate. One `Metrics` value (`server/src/metrics.rs`, `Clone`, handles shared through `Arc`, `Default` = a fresh, unexposed set) is built first in `main` and handed to everything that counts. No global state: tests build their own `Metrics` and read it through typed getters (`matches_live(Opponent)`, `duels_decided(reason)`, ...) or `encode()`. Who carries it: `AppState.metrics`; `Matchmaker::metered(m)` (a builder composing with `new`, `with_coin`, `with_invite_ttl`; unmetered = `Default`), which gives it to every match it starts (`Match::metered(m)`, also unmetered = `Default`); `Match::new` starts unmetered (`Default`) and `Match::into_rematch` chains `.metered(self.metrics.clone())` on the new match (so a rematch counts in the same set; G5 checks it on the test's own set); `main` chains `Matchmaker::new(storage.clone()).metered(metrics.clone())`; `practice::spawn(.., metrics)` (the session passes `state.metrics`); the concrete stores `RedisSessionStore`, `RedisAttemptStore`, `PgAccountStore`, `PgMatchHistoryStore` get `.metered(m)` (unmetered = `Default`), applied in `main` before `index_existing` runs. |
| D4 (Q4) | The metric set, all prefixed `fps_chess_`: `matches_live{opponent="human"|"bot"}` (gauge: a match from its start until its result, or its task stopping; a rematch is a new match), `duels_live` (gauge: a duel from its start until it is decided or its match stops), `practice_live` (gauge), `sockets` (gauge: open WebSocket sessions, any state), `queue_length{time_control}` (gauge, read from the matchmaker at scrape time, one series per preset, 0 included), `matches_finished_total{opponent}` (counter: a match that reached a result; no result, as when both left, does not count), `duels_decided_total{reason="eliminated"|"timeout"|"abandoned"}` (counter), `record_failures_total` (counter: a finished match whose `progress::record_result` returned an error, counted in `Match::finish`, where the call is wrapped as `metrics.postgres(record_result(..).await)`, so that failure also counts once in `postgres_errors_total`; `progress.rs` itself is unchanged), `redis_errors_total` and `postgres_errors_total` (counters: every error a Redis command or a PostgreSQL query returns inside the concrete stores above, counted where it is produced through `metrics.redis(result)` / `metrics.postgres(result)`, which pass the result through. The rule: in `session_tokens.rs`, `throttle.rs` (`RedisAttemptStore`), `accounts.rs` (`PgAccountStore`) and `history.rs` (`PgMatchHistoryStore`), every awaited Redis command, pipeline, SQL query, transaction begin or commit and pool acquire goes through one of them, `index_existing` included; a unique-violation that `PgAccountStore::create` turns into "username taken" is not an error and is not counted), `client_errors_total{outcome="logged"|"limited"|"invalid"}` (counter), the build as an OpenMetrics info metric, `fps_chess_build_info{build}` 1 (`# TYPE fps_chess_build info`), from `Config::build_id` (`BUILD_ID`, `dev` when unset or empty, passed to `Metrics::new` in `main`). Label values are lowercase snake case, exactly as listed (label structs hold `&'static str` from each enum's `as_str()`, since the derive cannot rename). Gauges are held by guards (`Live`: increment on creation, decrement on drop), so a panicking or aborted task cannot leave them high. **Where**: `Match::run` takes the match's guard (opponent `bot` when any seat is a bot) before `announce`, and drops it right after its main loop ends, before `finish` and the rematch window; in the same place it also takes the guard out of a duel the match ended in (`live.take()`; the phase itself is left as it was, so nothing a seat is shown changes), so `duels_live` falls before the 30 s window too; `matches_finished_total` rises in that one place, `if let Flow::End(Some(result))`, before `finish`. A no-result end (`Flow::End(None)`) drops the guard the same way and counts nothing. The duel's guard is a new field `live: Option<Live>` of `MatchPhase::Duel` (`MatchPhase::Duel { mv, duel, live }`), set in `start_duel` where the phase is built and dropped with the phase in `end_duel` before `duels_decided_total` rises; the other `{ duel, .. }` patterns are unchanged; `duels_decided_total{reason}` rises in `Match::end_duel` from its `Outcome`. The practice task holds its guard for its life; `session::run` holds the socket guard for its life. `queue_length` comes from `Matchmaker::queue_lengths()` (a sync read of the queues' mutex, counting seats whose `tx` is not closed), set into the gauges by the metrics handler just before encoding. |
| D5 (Q5) | **Client error report** (client `client/src/net/errorReport.ts`): `window.onerror` and `unhandledrejection` post `{kind: "error"|"rejection", message, stack, build, path}` to `POST /api/client-errors` with `fetch(..., {keepalive: true})`. `message` trimmed to 500 characters; `stack` to its first 20 lines and 4000 characters (empty string when there is none); `build` = `import.meta.env.VITE_BUILD_ID` or `dev`; `path` = `location.pathname` only. A rejection's message is the reason's `message` when it is an `Error`, else `String(reason)`. At most 5 reports per page load; a message already sent is not sent again. A failed post is ignored (never reported). No user agent, name, account or query string. |
| D6 (Q6) | `POST /api/client-errors` (`server/src/gateway/client_errors.rs`). **Order**: the handler takes the raw `Request`; (1) the rate limit, so every request spends budget, invalid ones included; over it → `429` with `Retry-After` (seconds to the window's end, at least 1), not logged, counted `limited`; (2) the size: then it extracts `Bytes::from_request(req, &state)` under the route's `DefaultBodyLimit::max(32 KiB)` (bigger bodies get axum's `413`, after the limit check so they spend budget too, not counted, never buffered past 32 KiB), and a body over 16 KiB → `400`, counted `invalid` (16 KiB, not 8: JSON escaping of a 4500-character report with non-ASCII text can pass 8 KiB); (3) JSON `{kind, message, stack, build, path}`: bad JSON, an unknown kind or a missing field → `400`, counted `invalid`; (4) valid → every field silently re-trimmed to D5's limits (counted in characters; the client counts UTF-16 units, an accepted difference) (`build` and `path` to 100 characters) and stripped of control characters (newlines kept only in `stack`), then `204` and one `warn!` line, target `client_error`, fields `kind`, `build`, `path`, `message`, `stack`, counted `logged`. The **report limit** (`services/report_limit.rs`, not the logins' **Attempt limit**): fixed one-minute windows in memory, each starting at the first check after the previous one expired (not clock-aligned), 10 per client IP and 120 in total; its API takes the time (`check(ip, now) -> Result<(), Duration>`), so tests drive the clock; it keeps only the current window's IPs, and an IP is added only while the window's total is under 120, so the map never holds more than 120 IPs. The client IP is `throttle::client_ip(peer, &state.trusted_proxies, &headers)` (ADR-0013's rule), called directly, not through `Throttle` (which is absent without Redis); with no peer address (`ConnectInfo` missing) the IP is `0.0.0.0`, one shared bucket. `AppState` gains `trusted_proxies` (a clone of `Config::trusted_proxies`, which `Throttle` also gets) and `report_limit`. No Redis or PostgreSQL needed. |
| D7 (Q7) | Build id: the Dockerfile declares `ARG BUILD_ID=dev` in the client stage before `npm run build` (`ENV VITE_BUILD_ID=$BUILD_ID`), and again in the runtime stage (`ENV BUILD_ID=$BUILD_ID`); `.github/workflows/docker.yml` passes `build-args: BUILD_ID=${{ github.sha }}`. The compose files never set `BUILD_ID` (local and compose builds report `dev`). Each `ARG` sits after its stage's dependency install layers (`npm ci`, the cargo dependency build), so a new commit does not invalidate those caches. |
| D8 (Q8) | `docs/observability.md`: start the collector (`--profile metrics`), reach the UI with an SSM port forward, ten queries, and reading client errors (`docker compose logs app \| grep client_error`). Linked from the README; CLAUDE.md = AGENTS.md mention both and add the hand-mirrored pair: the report body built in `client/src/net/errorReport.ts` ↔ `Report` in `server/src/gateway/client_errors.rs`. |

## Expected behaviours (tests)

Metrics core (`server/src/metrics.rs`):
- M1 A fresh `Metrics` encodes every family with its `# TYPE` line, `fps_chess_matches_live` with both opponent labels at 0, `fps_chess_duels_decided_total` with the three reasons at 0, `fps_chess_client_errors_total` with three outcomes at 0, and the build info with `build="dev"` (or the given build).
- M2 A live guard raises its gauge by one while held and lowers it when dropped (two guards → 2, one dropped → 1).
- M3 `queue_length` at scrape: with a matchmaker holding 2 open seats in `3+2` (and a third whose `mpsc::Receiver` the test dropped) and none elsewhere, the metrics page shows `queue_length{time_control="3+2"} 2` and `0` for the six other presets.
- M4 `metrics.redis(Err(..))` / `metrics.postgres(Err(..))` count one and return the error; `Ok` counts nothing.

Metrics listener and config:
- L1 With `METRICS_ADDR` set, `GET /metrics` on it answers 200 with the OpenMetrics content type and the families; `GET /other` → 404.
- L2 The game router's `GET /metrics` does not serve metrics (404 without a static dir).
- L3 `Config` parses `METRICS_ADDR`: unset or empty → none; `0.0.0.0:9100` → that address; `nope` → an error. `BUILD_ID` unset or empty → `dev`.
- L4 `sockets` counts an open WebSocket and drops when it closes (gateway test).

Game metrics (a real `Match` / matchmaker with paused time and a `Metrics` of the test's own):
- G1 A started match raises `matches_live{opponent="human"}`; its result lowers it and raises `matches_finished_total{opponent="human"}`, while the rematch window is still open.
- G2 A bot match (through `Matchmaker::metered(m).start_bot_match`) counts under `opponent="bot"` in both families.
- G4 A match that ends with no result (both away) lowers `matches_live` and does not count as finished.
- G5 An accepted rematch is live while it runs (`matches_live` is exactly 1: the first match's guard already dropped) and counts as a second finished match at its result (the metrics carried by `into_rematch`).
- G3 A capture raises `duels_live`; its end lowers it and raises `duels_decided_total{reason}` with the duel's reason (an elimination and a timeout); a match ending mid-duel (a resignation) has `duels_live` at 0 while its rematch window is still open.
- G6 A practice session raises `practice_live` while it runs and lowers it when its session is gone.
- G8 `pg_` test: a finished account match recorded to a pool that has been closed raises `record_failures_total` and `postgres_errors_total` by one each.
- G9 `redis_` test: `RedisSessionStore::delete_all` on an account whose index key holds a plain string (Redis answers WRONGTYPE) returns an error and raises `redis_errors_total`.

Client error endpoint (`gateway`, `services`):
- E1 A valid report → 204; `client_errors_total{outcome="logged"}` rises; the log line carries the fields (captured with a `tracing_subscriber::fmt` subscriber writing to a shared buffer through `MakeWriter`, set as the thread's default in a current-thread test).
- E2 Over-long fields are trimmed on the server (a 1000-character message logs 500); a control character in `message` is removed.
- E3 Bad JSON, an unknown kind, a missing field → 400, `invalid`; a 17 KiB body → 400, `invalid`.
- E4 The report limit: the 11th check from one IP within a minute is refused with the time to the window's end; another IP is allowed; after the window turns, the first IP is allowed again. Through the route: the 11th → 429 with `Retry-After`, `limited`, not logged.
- E5 The 121st check in a minute from any IPs is refused.
- E6 Behind a trusted proxy, two clients with different `X-Forwarded-For` are limited separately; from an untrusted peer the header is ignored.
- E7 Invalid requests spend the budget too (10 bad bodies, then a valid one → 429).
- E8 The report limit never holds more than 120 IPs in a window (200 different IPs checked: 120 allowed, 80 refused, 120 kept).
- E9 A 40 KiB body → 413 (axum's limit), not logged; a body of exactly 16 KiB is read (a valid report of that size → 204), one byte more → 400.

Client hook (`client/src/net/errorReport.ts`, pure parts with a fake `post` and fake `window`):
- C1 An error event builds `{kind: "error", message, stack, build, path}` with D5's limits (a 600-character message → 500; a 30-line stack → 20 lines; no stack → "").
- C2 A rejection with an `Error` uses its message and stack; with a string, `String(reason)` and `""`.
- C3 `path` has no query string (`/?join=ABCD2345` → `/`).
- C4 The sixth report of a page load is not sent; a repeated message is sent once.
- C5 A failing `post` throws nothing and sends no further report about itself.
- C6 `build` is `dev` when `VITE_BUILD_ID` is unset.

Deploy:
- P1 `deploy/prometheus.yml` scrapes `app:9100`; `docker compose -f docker-compose.prod.yml --env-file .env.prod.example --profile metrics config -q` succeeds (run by hand; noted in the docs).

## Edge cases and errors

- A scrape while matches start and end: gauges are atomics; no lock is held across awaits.
- A match task that panics: its guards drop with it, so `matches_live` / `duels_live` fall back.
- A rematch window keeps the old task alive: the old match is no longer live once it has its result.
- The client hook itself throws (e.g. `fetch` missing): caught, nothing sent.
- Many tabs of one player: limited per IP like any client.
- One abuser spending the global 120 per minute silences real reports for that minute: accepted (reports are diagnostics, not data; the per-IP limit keeps one honest client from doing it, ADR-0013's trusted-proxy rule keeps the IP honest).

## Affected files and interfaces

- New: `server/src/metrics.rs` (`Metrics`, `Live` guard, `Opponent`, `encode`), `server/src/gateway/client_errors.rs`, `server/src/services/report_limit.rs`, `docs/adr/0016-metrics-on-a-private-listener.md`, `client/src/net/errorReport.ts` (+ tests), `deploy/prometheus.yml`, `docs/observability.md`.
- Changed: `server/Cargo.toml` (`prometheus-client`), `GLOSSARY.md` (**Report limit**), `server/src/main.rs` (`AppState.metrics`, `AppState.trusted_proxies`, `AppState.report_limit`, the metrics listener), `server/src/config.rs` (`METRICS_ADDR`), `server/src/gateway/mod.rs` (route, sockets guard), `server/src/game/mod.rs` (`Match::metered`, guards, counters, record failures), `server/src/game/practice.rs`, `server/src/services/matchmaking.rs` (`metered`, queue lengths for scrape), the Redis / PostgreSQL stores and the sites that log their errors, `client/src/main.ts` (install the hook), `Dockerfile`, `.github/workflows/docker.yml`, `docker-compose.prod.yml`, `.env.prod.example`, `README.md`, `CLAUDE.md` = `AGENTS.md`.

## Slices

1. `Metrics` core (M1, M2, M4), `AppState.metrics`, `Config::build_id`, `METRICS_ADDR`, `metrics_router` and its task in `main` (no queue gauges yet) and `METRICS_ADDR` in `docker-compose.prod.yml` (L1–L3), the socket guard (L4). The slices land together on one branch; `metrics.rs` may carry a temporary `#[allow(dead_code)]` that the last code slice removes.
2. `Matchmaker::metered` and the queue lengths at scrape (M3).
3. `Match::metered`; matches and rematches: live and finished, bot opponent, no-result ends (G1, G2, G4, G5).
4. Duels and practice (G3, G6).
5. Store errors and record failures: the stores' `metered`, `main` wiring (G8, G9).
6. The client error endpoint and the report limit (E1–E7).
7. The client hook (C1–C6) and the build id (D7).
8. Prometheus in the prod stack, docs (P1, D8); ADR-0016 and the glossary are already written.

## As built

- D4 store errors: `RedisAttemptStore` already sent every Redis failure through one function, so it counts there
  (`fail`); the PostgreSQL stores count next to each `tracing::error!` that a failed query produces (the unique-violation
  branch of `create` excluded); `RedisSessionStore` wraps each command in `metrics.redis(..)`. A third `pg_` test checks
  the account and history stores on a closed pool.
- D2: the image is pinned (`prom/prometheus:v2.55.1`). The CI deploy never writes the host's compose file, so
  `docs/observability.md` lists what to copy into `EC2_APP_DIR` once (the config file, `METRICS_ADDR`, the service and
  its volume).
- D7: the client's build id type is declared in `client/src/env.d.ts`.
- The Dockerfile's client stage was built with `--build-arg BUILD_ID=test123` and the id found in the bundle; the server stage was not built locally. The compose file was checked with `config -q`.
