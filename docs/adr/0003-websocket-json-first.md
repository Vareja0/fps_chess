# ADR-0003: WebSocket + JSON first; WebTransport and binary later

Status: accepted (2026-11-14)

## Context

WebTransport gives unreliable datagrams (better for FPS state) but needs HTTP/3 and certificates, and browser support is still uneven.
WebSocket works everywhere and is trivial with axum.

## Decision

- WebSocket at `/ws`, JSON messages tagged by `type`.
- Snapshots are full state every tick (no deltas yet).
- Per-session outbound queue; snapshots are dropped, not queued, when a client falls behind.

## Consequences

- Head-of-line blocking under packet loss. Acceptable for prototyping.
- Bandwidth grows with entity count. Switch to binary (e.g. bincode/postcard) and delta snapshots when it matters; then consider WebTransport datagrams.
- Every accepted socket has TCP_NODELAY on (plan [tcp-nodelay](../plans/tcp-nodelay.md)), so small messages are not held back by Nagle's algorithm.
- Since [ADR-0010](0010-binary-hot-path.md) snapshots and inputs travel as binary frames; every other message stays JSON.
