# ADR-0016: Metrics on a private second listener

Status: accepted (2026-11-29, plan [observability](../plans/observability.md), #71).

The server needs Prometheus metrics (live matches, duels, sockets, queues, failures) that players must never see. The
game port is public behind the TLS proxy and also serves the built client from a static fallback.

## Considered options

- **`/metrics` on the game port**, blocked by the proxy: one listener, but privacy depends on every proxy config being
  right; a forgotten rule publishes it.
- **A second listener, `METRICS_ADDR`** (chosen): `GET /metrics` only on a separate port that the production compose
  never publishes, so only containers on the stack's network (the optional Prometheus) reach it. Unset, there is none.
- **Push to a gateway / an agent**: no listener at all, but one more moving part for a single server.

Library: `prometheus-client` (the OpenMetrics project's Rust client: typed counters and gauges with labels, no global
registry) over the `metrics` facade (a global recorder, which this codebase avoids) or a hand-written format.

## Consequences

- Privacy is a property of the deployment: whoever publishes `METRICS_ADDR`'s port publishes the metrics. The docs say
  so.
- `Metrics` is passed explicitly (in `AppState`, to the matchmaker, each match, the practice range and the four concrete Redis / PostgreSQL stores), so tests count with a
  set of their own.
