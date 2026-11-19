# ADR-0001: Authoritative Rust server with fixed tick and ECS

Status: accepted (2026-11-14)

## Context

The duel phase (ADR-0004) is a competitive FPS, which needs one source of truth for positions and hits, or clients can cheat and disagree.
Chess state also needs a single authority.

## Decision

- Server is authoritative. Clients send only inputs; server sends state.
- Rust on tokio. axum for HTTP and WebSocket.
- Each match runs in its own tokio task with a fixed tick (`TICK_RATE_HZ` = 60; 30 until plan [tick-60](../plans/tick-60.md)) and owns its world; sessions talk to it through an mpsc channel, so match state needs no locks.
  (Since #5 the fixed tick drives only the duel phase; the chess phase is event-driven with clock timers.)
- Simulation state lives in an ECS (hecs): small, no scheduler or engine attached, easy to swap.
- Movement step lives in `shared` so client prediction uses the same math.

## Consequences

- Clients need prediction + reconciliation for responsive movement (implemented).
- Hit detection will need lag compensation (rewind) later.
- One match per task scales across cores; crossing processes needs Redis pub/sub.
- Since #33 each duelist's applied input frames are capped by an **input budget** (+1 per tick, at most 267 ms of frames: 16 at 60 Hz), so a client sending frames faster than the tick rate gains no movement or trait recharge (plan [input-budget](../plans/input-budget.md)).
- Since plan [tick-60](../plans/tick-60.md) the tick is 60 Hz and every tick-counted duration (weapon intervals and reloads, trait timings, the rewind cap, the input budget) is written in milliseconds through `shared::ticks` (↔ `ticks` in `client/src/net/protocol.ts`), so a rate change keeps them in real time.
