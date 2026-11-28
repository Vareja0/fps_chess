# FPS Chess

A 3D multiplayer browser game: normal chess between two players, except every capture is
decided by a 1v1 first-person gunfight between the two pieces. The more valuable the piece,
the better its gun. Full rules: [docs/game-design.md](docs/game-design.md).

> Current state: two browser tabs can play a full game of chess with clocks, resign and draw offers.
> Captures start a first-person duel (left click shoots, 60 s limit) whose winner decides the square; a
> duelist who drops has 15 s to rejoin. Each piece fires its tier's weapon (#8) in the walled arena
> with cover (#9): the board hides, walls and cover collide and block shots.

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

Open http://localhost:5173. The first tab waits in the queue; open a second tab and the two are paired
into a match (one white, one black). How to play:

- **Board view**: drag to orbit, scroll to zoom. On your turn click one of your pieces to see its moves
  (green dots), then click a dot to move. Escape deselects. Pawns reaching the last rank ask for a piece.
- Yellow squares mark the last move, red the king in check. The status line shows whose turn it is and
  both clocks (10 minutes each).
- **Resign** (click twice to confirm) and **Offer draw** buttons sit under the status line.
- A capture starts a duel: click to lock the mouse, move with WASD. When it ends you are back on the board.
- At the end, **Play again** puts you back in the queue.

### With PostgreSQL and Redis

```sh
docker compose up -d
cp .env.example .env    # then export the variables, e.g. `set -a; . ./.env; set +a`
cargo run -p server     # applies migrations from server/migrations at startup
```

With both stores up, the menu offers **Log in / Sign up** (accounts keep a
rating, matches played and wins; ADR-0009). The REST endpoints:

| Endpoint | Body | Success | Errors |
| --- | --- | --- | --- |
| `POST /api/auth/signup` | `{username, password}` | 201 `{token, account}` | 400 invalid, 409 taken, 503 no stores |
| `POST /api/auth/login` | `{username, password}` | 200 `{token, account}` | 401 wrong credentials, 503 no stores |
| `POST /api/auth/logout` | `Authorization: Bearer {token}` | 204 (always) | |

The token goes in the WebSocket `join`. Without PostgreSQL or Redis (or if
either fails to connect or migrate) the server runs guest-only.

### With Docker (one image)

The `Dockerfile` builds the client and a release server into one image; the
server serves the built client (`STATIC_DIR`) and the WebSocket on port 3000.

```sh
docker build -t fps-chess .
docker run -p 3000:3000 fps-chess              # without PostgreSQL / Redis
docker compose --profile app up --build        # with them; http://localhost:3000
```

The server applies migrations at startup, so the compose stack needs no extra step.

### With Docker, live (no rebuilds)

```sh
docker compose --profile dev up    # http://localhost:5173
```

The `dev` profile bind-mounts the source: the client runs Vite and hot-reloads,
and the server recompiles and restarts on any change in `server/` or `shared/`
(`cargo watch`). The first start installs cargo-watch and compiles the server
(a few minutes); build output, the cargo registry and `node_modules` live in
named volumes, so later starts are quick. Stop with `docker compose --profile dev down`.

### Production

`docker-compose.prod.yml` runs the same image with PostgreSQL and Redis on a
private network (no database ports published), restart policies, healthchecks,
persistent volumes and capped logs. Secrets come from `.env.prod` (git-ignored):

```sh
cp .env.prod.example .env.prod                # set POSTGRES_PASSWORD
docker compose -f docker-compose.prod.yml --env-file .env.prod up -d --build
```

The app binds to `127.0.0.1:3000` by default: put a TLS reverse proxy in front
(the client uses `wss://` under https), or set `APP_BIND=0.0.0.0`. Behind a
proxy, set `TRUSTED_PROXIES` in `.env.prod` to the proxy's address (IPs or
CIDRs, e.g. `172.16.0.0/12` for a host proxy through the Docker bridge): login
and signup attempt limits (ADR-0013) then count each player's IP from
`X-Forwarded-For`; unset, every player shares the proxy's IP.

### Continuous deployment (EC2)

Pushes to `main` (and pull requests) only run the tests (`ci.yml`). Releasing
is merging `main` into the `production` branch:

```sh
git checkout production && git merge --ff-only main && git push origin production
```

`.github/workflows/docker.yml` runs on every push to `production`: CI (the reusable
`ci.yml`) → build and push `varejao/fps-chess:latest` and `:sha-<commit>` to
Docker Hub → deploy through AWS Systems Manager Run Command (no SSH, port 22
can stay closed): the job assumes an AWS role over GitHub OIDC (no stored AWS
keys) and has the host run, in `EC2_APP_DIR`, `docker compose pull` and
`up -d --wait` with its own compose file and `.env` (never overwritten), with
`APP_TAG=sha-<commit>` exported; the job fails if the stack does not turn
healthy.

Variables in the `fps-chess` GitHub environment (secrets: `DOCKERHUB_USERNAME`,
`DOCKERHUB_TOKEN`):

| Variable | Value |
|---|---|
| `AWS_ROLE_ARN` | the deploy role below |
| `AWS_REGION` | the instance's region, e.g. `us-east-1` |
| `EC2_INSTANCE_ID` | `i-...` |
| `EC2_APP_DIR` | absolute dir on the host with its compose file and `.env` (the script runs as root) |

One-time AWS setup (see `docs/deploy-ssm.md` for the exact commands):

1. Instance: SSM agent running (preinstalled on Amazon Linux and Ubuntu AMIs),
   an instance profile with `AmazonSSMManagedInstanceCore`, outbound HTTPS.
   It shows as *Online* in Systems Manager → Fleet Manager.
2. IAM OIDC provider `token.actions.githubusercontent.com`.
3. Role `fps-chess-deploy` trusted only by this repo's `fps-chess` environment,
   allowed only `ssm:SendCommand` (`AWS-RunShellScript` on this instance) and
   `ssm:GetCommandInvocation`.
4. The host's compose file names the app image `varejao/fps-chess:${APP_TAG:-latest}`
   (or `:latest`), not only `build: .`, so a pull replaces it.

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
cd client && npm ci && npm test && npm run build   # unit tests, typecheck + bundle
```

`rustup component add rustfmt clippy` if fmt or clippy is missing.
