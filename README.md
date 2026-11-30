# FPS Chess

**Chess where every capture is a gunfight.** Play a normal game of chess in 3D, but when a piece takes another, the
two drop into a 1v1 first-person duel in an arena, and the winner keeps the square. The better the piece, the better
its gun: a pawn can still take a queen, if it outshoots her.

**Play it in your browser at [fpschess.com.br](https://fpschess.com.br)** (no install, guests welcome).

![Architecture overview](docs/architecture/overview.png)

## Features

- **Chess with stakes.** Full chess rules with clocks (seven time controls, 1+0 to 15+10), draw offers and resigning.
  A capture is only a *try*: lose the duel and your attacker is gone, the defender stays.
- **Duels.** A 3 s countdown, then 60 s to bring the other piece down, in one of four arenas (Crucible, Crossroads,
  Monolith, Split), never the same twice in a row. Each piece moves with its own **trait**: the pawn charges, the
  knight double-jumps, the bishop dashes diagonally, the rook sprints, the queen dashes, the king blinks.
- **Play anyone.** A queue per time control, **private matches** by invite link, a **rematch** after every game, and
  **bots** at three levels that play both phases by the same rules as a player.
- **Accounts (optional).** Glicko-2 ratings, match history with every duel's stats, a profile with a rating graph,
  a leaderboard. Guests can play everything except the rated parts.
- **Practice range.** Try any piece's weapon and trait against a target dummy, with accuracy and time-to-kill stats.
- **Polish.** Animated pieces and board, per-gun tracers and impacts, synthesised sound for every event, five board
  themes, rebindable keys, a connection indicator, and English and Brazilian Portuguese.

## Pieces and guns

| Piece | Weapon | Trait |
| --- | --- | --- |
| Pawn | Pistol | Forward charge |
| Knight | Shotgun | Double jump |
| Bishop | SMG | Diagonal dash |
| Rook | Assault rifle | Sprint |
| Queen | LMG | Dash |
| King | Assault rifle | Blink (short teleport) |

Exact numbers, the duel rules and everything else: [docs/game-design.md](docs/game-design.md).

## How it's built

- **Server:** Rust ([tokio](https://tokio.rs/), [axum](https://github.com/tokio-rs/axum)), authoritative: clients
  send only moves and inputs, and the server runs chess ([cozy-chess](https://github.com/analog-hors/cozy-chess)),
  clocks and every duel at a fixed 60 Hz tick (one task per match, an ECS with [hecs](https://github.com/Ralith/hecs)),
  with client-side prediction and lag-compensated hit detection.
- **Client:** TypeScript + [Three.js](https://threejs.org/), bundled with Vite; toon-shaded models authored in
  Blender.
- **Network:** WebSocket, JSON for game events and a compact binary format for snapshots and inputs; REST for
  accounts, history and the leaderboard.
- **Storage:** PostgreSQL (accounts, ratings, match history) and Redis (sessions, attempt limits). Both are optional:
  without them the server runs guest-only.
- **Shared crate:** the chess model, the wire protocol and the movement step, used by the server and mirrored by the
  client so prediction matches the server exactly.

Design decisions are recorded as ADRs in [docs/adr/](docs/adr/); the architecture is in
[docs/architecture/README.md](docs/architecture/README.md); domain terms are in [GLOSSARY.md](GLOSSARY.md).

```
client/     Browser game (Vite + TypeScript + Three.js)
server/     Rust game server: gateway (sockets, REST), game (match loop, duels, bots), services, storage
shared/     Rust crate: chess model, wire protocol, movement step, arenas, weapons
docs/       Game design, architecture, ADRs, feature plans
```

## Run it locally

Requirements: Rust (stable) and Node 20+. Docker only for PostgreSQL / Redis.

```sh
cargo run -p server                         # port 3000, guest-only without a database
cd client && npm install && npm run dev     # http://localhost:5173 (proxies /ws and /api)
```

Open two tabs to play yourself, or press **Play vs bot**.

**With accounts** (PostgreSQL and Redis):

```sh
docker compose up -d
cp .env.example .env && set -a && . ./.env && set +a
cargo run -p server                         # applies migrations at startup
```

**In Docker:** `docker compose --profile app up --build` (one image, http://localhost:3000), or
`docker compose --profile dev up` for live reload of both client and server without rebuilds.

## Tests and checks

CI runs these on every push and pull request:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace                       # PostgreSQL / Redis tests need TEST_DATABASE_URL / TEST_REDIS_URL
cd client && npm ci && npm test && npm run build
```

## Deployment

Merging `main` into the `production` branch releases: GitHub Actions runs the tests, pushes the image to Docker Hub
and deploys it to EC2 through AWS Systems Manager (no SSH). The production stack is `docker-compose.prod.yml`
(PostgreSQL and Redis on a private network, behind a TLS proxy; set `TRUSTED_PROXIES`). Setup:
[docs/deploy-ssm.md](docs/deploy-ssm.md).

```sh
git checkout production && git merge --ff-only main && git push origin production
```

## Observability

Prometheus metrics on a private listener (`METRICS_ADDR`) with an optional Prometheus in the production stack
(`--profile metrics`), and players' browser errors logged as client error reports: [docs/observability.md](docs/observability.md).

## 3D models

Sources live uncompressed in `client/assets-src/` (pieces, guns and the modular arena kit); the game loads compressed
copies from `client/public/models/`. After changing a source, run `cd client && npm run optimize:models`. Never edit
or re-optimise the files in `public/models/` by hand.
