# FPS Chess

A 3D multiplayer browser game that mixes chess with first-person shooting.
Players walk a giant chessboard in first person; chess pieces are entities in the arena.
The actual game rules (how chess and combat interact) are still being designed.

- **Client:** TypeScript + [Three.js](https://threejs.org/), bundled with Vite
- **Server:** Rust, tokio + axum, authoritative fixed-tick simulation on an ECS (hecs)
- **Storage:** PostgreSQL (accounts, progress), Redis (sessions, pub/sub)

![Architecture overview](docs/architecture/overview.png)

See [docs/architecture/README.md](docs/architecture/README.md) for how the pieces fit together.

## Layout

```
client/     Browser game (Vite + TS + Three.js)
server/     Rust game server (axum gateway, game loop, services, storage)
shared/     Rust crate: chess model, wire protocol, movement step
docs/       Architecture, ADRs, agent config
```

## Running locally

Requirements: Rust (stable), Node 20+. Docker only if you want PostgreSQL/Redis.

```sh
# 1. Server (port 3000). Runs without a database by default.
cargo run -p server

# 2. Client (port 5173, proxies /ws to the server)
cd client && npm install && npm run dev
```

Open http://localhost:5173, click to lock the mouse, move with WASD.
Open a second tab to see another player.

### With PostgreSQL and Redis

```sh
docker compose up -d
cp .env.example .env    # then export the variables, e.g. `set -a; . ./.env; set +a`
sqlx migrate run --source server/migrations   # needs `cargo install sqlx-cli`
cargo run -p server
```

## Checks

```sh
cargo test --workspace
cd client && npm run build   # typecheck + bundle
```
