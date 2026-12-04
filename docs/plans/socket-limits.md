# Plan: socket limits (message size, rate, idle timeout)

Issue: #70. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Socket limits**, **Idle timeout**, **Session**, **Input
frame**, **Input budget**, **Metrics**, **Away budget**), [ADR-0010](../adr/) (binary inputs, JSON otherwise),
[ADR-0006](../adr/) (a dropped player keeps their seat and rejoins), [ADR-0016](../adr/0016-metrics-on-a-private-listener.md),
[plan input-budget](input-budget.md), [plan observability](observability.md). No ADR: every number is easy to change.

## Goal

No single WebSocket can cost the server much: incoming messages are small, each socket's input frames and JSON
messages are rate-limited (excess dropped, sustained abuse closed), and a connection that has gone silent is closed
within a minute, while honest players, including in background tabs, never notice.

## Out of scope

- Limits on what the server sends; per-IP or global connection limits; REST endpoints (#58 has its own limits).
- Any client change (the browser answers protocol pings itself; the client's JSON `ping` stays as it is).
- Changing the **Input budget** (#33), which still decides what a duel applies.

## Decisions

| # | Decision |
|---|---|
| D1 | **Message size**: `WebSocketUpgrade::max_message_size(4096)` and `max_frame_size(4096)` (bytes). A larger incoming message makes the stream yield an error, and the session loop already ends on an error: the socket closes without a Close frame (tungstenite just errors; the session's `close` runs as for any disconnect). It is counted `oversize` when the error is tungstenite's capacity error: `axum::Error::into_inner()` downcast to `tungstenite::Error` matching `Error::Capacity(_)` (`tungstenite = "0.29"` becomes a server dependency, the version axum 0.8.9 uses); any other stream error is not counted. |
| D2 | **Rates**: two token buckets per socket, each full at the start. **Input frames** (binary messages): refill 120 per second, hold 120 (a 1 s network stall's backlog; a drop beyond it is harmless, the **Input budget** would not apply it anyway). **JSON** (text messages): refill 10 per second, hold 20. Arithmetic is exact, in micro-tokens (`u64`): a bucket holds `burst × 1_000_000` at most and gains `elapsed_µs × per_sec` at each message (elapsed since its last refill, from `Instant`s); a message needs 1_000_000. `Rate { per_sec: u32, burst: u32 }`, both ≥ 1. Each message takes one token of its kind; with less than one token it is **dropped**: not parsed, not answered (no `Error`), counted `dropped`. Protocol frames: see D6b. A binary message that is not a valid input frame still takes an input token before it is decoded (if admitted, it is ignored as today: `client_message` returns nothing for it). |
| D3 | **Sustained abuse**: drops are counted in fixed 10 s windows (a window starts at the first drop after the previous window ended; a drop exactly 10 s after the window's start opens a new window). Accepted messages do not touch the window. The 200th drop within a window closes the socket: the server sends a Close frame with code 1008 (policy violation) and reason `too many messages`, then the session ends as on any disconnect (a seat in a match goes away under ADR-0006 and may rejoin). Counted `abuse` (and that message `dropped` as well). |
| D4 | **Idle timeout**: the server sends a WebSocket protocol Ping (empty payload) every 20 s, the first 20 s after the socket opens (`interval_at(now + ping_every)`); any incoming frame (message, Ping, Pong, Close) resets the socket's silence. After 60 s with no incoming frame the server sends a Close frame with code 1001 (going away) and reason `idle`, and the session ends as on any disconnect. Counted `idle`. Browsers answer protocol pings without JS, so a background tab whose JS timers are throttled (Chrome: down to once a minute) stays connected; an active client's JSON `ping` every second resets the silence anyway. |
| D5 | **Where the numbers live**: `SocketLimits { max_message: usize, input: Rate, json: Rate, abuse_drops: u32, abuse_window: Duration, ping_every: Duration, idle_after: Duration }` with `Rate { per_sec: u32, burst: u32 }` (`SocketGate::new` asserts both ≥ 1), `Default` = the production values above, in `server/src/gateway/limits.rs`; `AppState.socket_limits: SocketLimits` (main uses `Default`; every `AppState` literal in tests gains `socket_limits: Default::default()`). |
| D6 | **The per-socket rule is pure**: `SocketGate::new(&SocketLimits, now: Instant)` with `admit(kind: Kind, now: Instant) -> Admit` where `Kind` is `Input` / `Json` and `Admit` is `Accept` / `Drop` / `Close` (`Close` = this drop is the 200th of the window). The session holds one gate and calls it for every text or binary message before `client_message`. |
| D6a | **Session loop**: `run`'s `select!` gains two arms: the ping tick (`interval_at(now + ping_every, ping_every)`, sends `Message::Ping` empty) and the silence deadline (a pinned `tokio::time::Sleep`, reset to `now + idle_after` on every incoming frame). Raw frames go out through `Session::send_raw(Message) -> bool` (the sink as `send` uses it). On `Admit::Close` or the deadline the loop sends the Close frame with `send_raw` (best effort) and breaks; `session.close()` runs as after any disconnect. The largest legitimate client message is about 200 bytes (`join` with a 20-character name and a session token; an input frame is about 30), so 4096 leaves a 20× margin. |
| D6c | **Stuck peer**: every write to the socket (`send` and `send_raw`) is bounded by a 5 s `tokio::time::timeout`; a write that times out counts as a failed send (the session ends), so a peer that stops reading cannot hold the loop past its idle deadline. Any incoming frame, admitted or dropped, resets the silence (a flooder is ended by the abuse close instead). On a stream error the loop's arm becomes `Some(Err(e)) => { if is_oversize(&e) { count oversize } break }`. |
| D6b | **Protocol frames**: an incoming Ping takes a JSON token (tungstenite answers each with a Pong, so a Ping flood would otherwise cost work and keep an idle socket alive); a dropped Ping is not answered by us but tungstenite may already have queued its Pong (accepted). Pong and Close take no token. Browsers never send Pings. A dropped `join` or `rejoin` leaves that client waiting; honest clients send a few JSON messages a second at most, so this only meets abusers (accepted). |
| D7 | **Metrics**: counter `fps_chess_socket_limited_total{reason}`, reasons `dropped`, `oversize`, `abuse`, `idle` (lowercase `&'static str`, like the other labels); `Metrics::socket_limited(LimitReason)`. `docs/observability.md`'s metric table gains it. |
| D8 | **Grafana**: the Health row of `deploy/grafana/dashboards/fps-chess.json` gains a stat "Socket limits hit (24 h)" (`sum(increase(fps_chess_socket_limited_total[24h])) or vector(0)`, green at 0, orange above) and the "errors per hour" time series gains a query `sum by (reason) (increase(fps_chess_socket_limited_total[1h]))` with legend `socket {{reason}}`. |
| D9 | **Glossary**: **Socket limits**, **Idle timeout** (already written to `GLOSSARY.md` with this plan). Docs: CLAUDE.md = AGENTS.md one sentence. |

## Expected behaviours (tests)

Pure gate (`server/src/gateway/limits.rs` tests), times as `t0 + ms`:

- G1: a fresh gate accepts 20 JSON at `t0`, drops the 21st; at `t0 + 99 ms` drops; at `t0 + 100 ms` accepts one (10/s), then drops.
- G2: inputs and JSON are separate: after the JSON bucket is empty at `t0`, 120 inputs are accepted at `t0`, the 121st dropped.
- G3: the input bucket emptied at `t0` (120 inputs), then one input at `t0 + k × 8_334 µs` for k = 1..=600 (just under 120/s for 5 s): all 600 accepted. From a full JSON bucket, 60 JSON at `t0 + k × 16_667 µs` for k = 0..60: exactly 29 accepted (20 banked + 9 refilled by `59 × 16_667 µs`), 31 dropped.
- G4: refill stops at the bucket size: after 10 s idle, 20 JSON accepted at once and the 21st dropped.
- G5: abuse (JSON bucket kept empty): 199 drops within 10 s → each `Drop`; the 200th → `Close`. 199 drops in a window starting at `t0`, then one at exactly `t0 + 10 s` → `Drop` (a new window), never `Close`.

Socket (`server/src/gateway/mod.rs` tests, real server and `tokio-tungstenite` client; a `serve_limited(SocketLimits)` helper):

- W1: a 5000-byte text message → the socket closes (the client's next read within 2 s is a Close, an error or the end of the stream: any of them); `socket_limited_total{reason="oversize"}` is 1. A 4000-byte text message (not valid JSON) is answered by today's `error` and the socket stays open.
- W2: with JSON `{per_sec: 1, burst: 3}`, 6 `ping`s sent at once → exactly 3 `pong`s within 1 s, then silence for 500 ms; `dropped` is 3.
- W3: with JSON `{1, 1}` and `abuse_drops: 5`, 10 `ping`s at once → the client receives a Close frame with code 1008; `abuse` is 1.
- W4: with `idle_after` 400 ms and `ping_every` 50 ms (wide margins for a loaded CI machine; timing is not asserted exactly), a client that keeps reading (tokio-tungstenite answers each Ping with a Pong when it reads) and sends nothing else stays open for 1 s and has received at least one protocol Ping; on a second server whose `ping_every` is 10 s (a client that reads a Ping first writes its Pong, which fails on the closed socket before the Close is read), a client that reads nothing for 900 ms then reads a Close frame with code 1001; `idle` is 1 (asserted after the second connection only).
- W5: the existing gateway tests (join, match, rejoin) pass unchanged with the defaults.

Classifier (`server/src/gateway/limits.rs`): K1 `is_oversize(&axum::Error)` is true for an `axum::Error::new(tungstenite::Error::Capacity(..))` and false for `axum::Error::new(tungstenite::Error::ConnectionClosed)` and for an `io::Error`.

Metrics (`server/src/metrics.rs`): M1 `socket_limited(reason)` increments the labelled counter (cfg(test) getter), rendered as `fps_chess_socket_limited_total{reason="dropped"}`.

## Edge cases

- A legitimate stall burst: at most 15 input frames at once (client `MAX_FRAME_S` 0.25 s) and 60 per second on average: far inside 120 burst / 120 per second.
- A rejoin opens a new socket with full buckets.
- The idle Close and the abuse Close are best effort: if sending the Close fails, the session still ends.
- A Close frame from the client ends the session as today (it takes no token).

## Files

`server/src/gateway/limits.rs` (new), `server/src/gateway/mod.rs` (upgrade limits, tests), `server/src/gateway/session.rs` (gate, ping interval, idle), `server/src/main.rs` (`AppState.socket_limits`), every test `AppState` literal (`gateway/*.rs`), `server/src/metrics.rs`, `deploy/grafana/dashboards/fps-chess.json`, `docs/observability.md`, CLAUDE.md = AGENTS.md.

## Slices

Clippy runs with `-D warnings` on a binary crate, so nothing lands unused: each piece comes with its first use.

Fields and variants arrive with their first use: `SocketLimits` starts with `max_message` only, `LimitReason` with `Oversize` only.

1. Mechanical: `SocketLimits { max_message }` (with its `Default`) in `AppState`, every literal updated (one commit of
   its own); the upgrade uses `max_message` (W1's "a 4000-byte message is answered"). No behaviour change beyond the size limit.
2. `oversize`: the `tungstenite` dependency (Cargo.lock updated), `is_oversize` (K1), the metrics counter with `LimitReason::Oversize` (M1), W1, and the counter's row in `docs/observability.md` (each later reason is added to it in its slice).
3. The gate (G1–G5) wired into the session with `input`, `json`, `abuse_*` and `Dropped`, `Abuse`: drops (W2) and the abuse close (W3).
4. Idle timeout and protocol pings with `ping_every`, `idle_after` and `Idle` (W4).
5. Grafana panels, CLAUDE.md = AGENTS.md.
