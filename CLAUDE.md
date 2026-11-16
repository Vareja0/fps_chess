# FPS Chess

3D browser game: two-player chess where every capture is decided by a 1v1 FPS duel; better piece = better gun.
Rust authoritative server, Three.js client.
Read `docs/game-design.md` for rules, `docs/architecture/README.md` before structural changes, `GLOSSARY.md` for terms.
Current code: queued players are paired into matches that run server-side chess with clocks; captures start a real duel (health, 60 s limit, 15 s rejoin grace) where each piece fires its tier's weapon (table in `shared/src/weapons.rs`); duels run in the placeholder arena (#9): server and prediction collide with its walls and cover, hitscan and tracers stop at them, and the client hides the board in first person (ADR-0004, ADR-0006). Players may log in (#13, ADR-0009): REST auth, a Redis session token in `join`, progress written to PostgreSQL after each match; guests play as before.

## Layout

- `server/`: Rust (tokio, axum, hecs). `gateway/` sockets, `game/` per-match tick loop, `services/` auth + matchmaking, `storage/` Postgres + Redis (both optional).
- `shared/`: Rust crate: chess model, wire protocol, movement step.
- `client/`: Vite + TypeScript + Three.js.

## Commands

- Server: `cargo run -p server` (port 3000)
- Client: `cd client && npm run dev` (port 5173, proxies `/ws`)
- Tests: `cargo test --workspace`
- Lint (CI fails on any finding): `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`
- Client unit tests (Vitest, pure modules in `client/src/game`, `client/src/ui/text.ts`, `client/src/render` palette / toon materials / meshes without WebGL, shipped-model check in `client/scripts`): `cd client && npm test`
- Client typecheck + build: `cd client && npm run build`
- Infra: `docker compose up -d` (Postgres, Redis)
- Whole app in Docker (server serves the built client via `STATIC_DIR`): `docker compose --profile app up --build`

## Rules

- Server is authoritative: client sends inputs only, never positions or outcomes.
- `shared/src/protocol.rs` ↔ `client/src/net/protocol.ts` `shared/src/movement.rs` ↔ `client/src/game/movement.ts` (the motion state step, ADR-0007) the aim maths in `server/src/game/duel.rs` ↔ `client/src/game/aim.ts` the shot-vs-box maths (`ray_box`, `obstacle_distance`) in `server/src/game/duel/combat.rs` ↔ `client/src/game/arena.ts` (`rayBox`, `ownTracerLength`), square ↔ world mapping in `shared/src/chess.rs` (`world_center`) ↔ `client/src/render/meshes.ts` (`squareCenter`), and the display-name rules in `server/src/services/auth.rs` (`guest`) ↔ `client/src/game/name.ts` (`validateName`, kept in step modulo the noted Unicode drift, plan interface D2) are mirrored by hand. Change both together (ADR-0002).
- Match state is owned by its task; reach it through `MatchCommand`, never shared locks.

## Agent skills

### Issue tracker

Issues tracked in GitHub Issues (`Vareja0/fps_chess`) via `gh` CLI. See `docs/agents/issue-tracker.md`.

### Triage labels

Default five canonical labels: `needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`. See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: one `GLOSSARY.md` + `docs/adr/` at repo root. See `docs/agents/domain.md`.
