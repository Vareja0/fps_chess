# Plan: TCP_NODELAY on every accepted socket

Issue: none (latency review item 2, after per-frame-fire). Relies on [ADR-0003](../adr/0003-websocket-json-first.md).
Qn = the grilling questions (all answered "yes" to the recommendation).

## Goal

The server's WebSocket messages (snapshots, state) leave at once: Nagle's algorithm is off on every accepted TCP
socket. Today `axum::serve` keeps Nagle on, so a small write can wait for the peer's ACK (with delayed ACKs, tens of
milliseconds on real networks).

## Out of scope

The browser side (not configurable from page code); the Vite
dev proxy for `/ws`; any production reverse proxy (Docker serves directly).

## Decisions

| # | Decision |
| --- | --- |
| D1 | **One place** (Q1): `gateway::listener(tokio::net::TcpListener) -> impl axum::serve::Listener` wraps the listener with `ListenerExt::tap_io`, calling `set_nodelay(true)` on each accepted stream. `gateway::serve(tcp, app)` serves through it; `main.rs` and the gateway test servers call `gateway::serve`, so tests run the production path (a revert inside `main.rs` itself is not test-guarded: accepted). |
| D2 | **Failure** (Q2): a `set_nodelay` error is logged (`tracing::warn!`, once per affected connection: accepted, it should never happen on TCP) and the connection is kept. |
| D3 | **Docs** (Q4): one consequence line in ADR-0003. |

## Expected behaviours (tests, `server/src/gateway/mod.rs`)

- N1 (Q3): a TCP connection accepted through `gateway::listener` has `nodelay()` true on the server-side stream.
- Existing gateway tests keep passing when served through `gateway::listener`.

## Affected files

`server/src/gateway/mod.rs`, `server/src/main.rs`, `docs/adr/0003-websocket-json-first.md`, this plan.

## Slices

1. N1 red → `gateway::listener` → green; `main.rs` and test servers use it; ADR line.
