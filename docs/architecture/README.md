# Architecture

![Overview](overview.png)

Three tiers: browser client, one Rust server process, and backing stores.

> The code below is the skeleton: two-player free-roam FPS matches on the board. The target game
> ([game-design.md](../game-design.md), ADR-0004) makes each match a two-player state machine:
> turn-based chess, with captures resolved by a real-time duel that reuses the tick loop described here.

## Browser (client/)

| Box in diagram | Code | Role |
| --- | --- | --- |
| Rendering (Three.js) | `client/src/render/scene.ts` | Board, lights, one mesh per networked entity, first-person camera. Board (node `board`) and pieces (nodes `piece_<kind>_<color>_NN`) come from `client/public/models/chess-set.glb` (compressed from `client/assets-src/` by `npm run optimize:models`), scaled so a model square matches `SQUARE_SIZE`; board surface sits at y = 0 |
| Local prediction | `client/src/game/prediction.ts`, `interpolation.ts`, `movement.ts` | Predict own player, reconcile on snapshots; interpolate remote entities 100 ms in the past |
| UI and assets | `client/src/ui/`, `client/src/assets/loader.ts` | HUD/overlay; glTF loading from `VITE_ASSETS_URL` (CDN) or `/models` in dev |

`client/src/input/controls.ts` turns pointer-lock mouse + WASD into one `InputFrame` per tick.
`client/src/net/` holds the WebSocket wrapper and the TypeScript mirror of the protocol.

## Transport

WebSocket at `/ws`, JSON messages tagged by `type`. WebTransport is a later option (ADR-0003).
Vite proxies `/ws` in dev so the client always uses a same-origin URL.

## Server (server/)

| Box in diagram | Code | Role |
| --- | --- | --- |
| Gateway (axum + sessions) | `server/src/gateway/` | `/health`, `/ws` upgrade; one task per socket. A session is Idle, Queued (after `Join`, replies `Welcome`) or in a match (after the match sends it `Assigned`); each `Join` gets a fresh event channel |
| Game loop (ECS, fixed tick) | `server/src/game/` | One tokio task per match with two seats (white, black), `TICK_RATE_HZ` = 30, hecs world, systems apply inputs then emit snapshots. Sends each seat `Assigned` then `MatchStarted` before any snapshot; a player leaving (or whose session is gone) ends it with `MatchEnded` |
| Chess rules | `server/src/rules/` | `ChessGame`: legal moves, capture detection, applying quiet moves and duel-resolved captures (failed captures, exposed king, king capture), results. Wraps `cozy-chess` (ADR-0005). Not yet wired into matches (#5) |
| Services (auth, matchmaking) | `server/src/services/` | Guest auth stub; in-memory FIFO queue that pairs players two at a time into a new match, side by coin flip |

`server/src/storage/` connects to PostgreSQL and Redis when `DATABASE_URL` / `REDIS_URL` are set, otherwise runs without them.

## Shared (shared/)

Rust crate used by the server and mirrored by hand in the client:

- `chess.rs`: `Board`, `Piece`, `Square`, square-to-world mapping (`SQUARE_SIZE`)
- `protocol.rs`: `ClientMessage`, `ServerMessage`, `InputFrame`, `EntityState`
- `movement.rs`: deterministic `step()` used for both authority and prediction

## Network loop, one tick

```
client                                server (match task)
------                                -------------------
sample input (seq n) ──Input──▶       queue per player
predict locally                       tick: apply queued inputs, ack = last seq
                       ◀──Snapshot──  send state + ack to every client
reconcile: reset to server pos,
replay inputs with seq > ack
remote entities: interpolate
```

## Backing stores

- **PostgreSQL**: accounts, progress (`server/migrations/`)
- **Redis**: sessions, pub/sub between server processes (not used yet)
