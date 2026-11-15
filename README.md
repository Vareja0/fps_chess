# FPS Chess

A 3D multiplayer browser game: normal chess between two players, except every capture is
decided by a 1v1 first-person gunfight between the two pieces. The more valuable the piece,
the better its gun. Full rules: [docs/game-design.md](docs/game-design.md).

> Current state: players are paired into a match and the server runs real chess with clocks, resign and
> draw offers. Captures start a 5 s stand-in duel (first person, attacker always wins) until the real duel
> (#7). The client can't make moves yet (#6), so moves come only from tests for now.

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
The first tab waits in the queue; open a second tab and the two are paired into a match
(one white, one black). Each tab shows the board from its own side, with a status line for turn and clocks.

### With PostgreSQL and Redis

```sh
docker compose up -d
cp .env.example .env    # then export the variables, e.g. `set -a; . ./.env; set +a`
sqlx migrate run --source server/migrations   # needs `cargo install sqlx-cli`
cargo run -p server
```

## 3D models

Source models live uncompressed in `client/assets-src/`. The game loads compressed copies from
`client/public/models/` (meshopt geometry + WebP textures, decoded by three.js). After changing a
source model, regenerate:

```sh
cd client && npm run optimize:models
```

Never edit the files in `public/models/` by hand, and never re-optimize an already optimized file
(compression is lossy and would stack).

## Checks

CI (`.github/workflows/ci.yml`) runs these on every push to `main` and on every pull request.
Run them locally before pushing:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd client && npm ci && npm run build   # typecheck + bundle
```

`rustup component add rustfmt clippy` if fmt or clippy is missing.
