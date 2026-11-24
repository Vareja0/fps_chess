# FPS Chess

3D browser game: two-player chess where every capture is decided by a 1v1 FPS duel; better piece = better gun.
Rust authoritative server, Three.js client.
Read `docs/game-design.md` for rules, `docs/architecture/README.md` before structural changes, `GLOSSARY.md` for terms.
Current code: queued players are paired, per **time control** (#42: seven presets, 1+0 to 15+10, with increment; `shared/src/time_control.rs`), into matches that run server-side chess with clocks; captures start a real duel (a 3 s **duel countdown** where both can only aim (#45), then health, 60 s limit, 15 s rejoin grace) where each piece fires its tier's weapon (table in `shared/src/weapons.rs`); each duel is fought in an arena drawn from the **arena pool** (the 36 × 36 m **Crucible**, **Crossroads**, **Monolith** and **Split**, never the previous duel's; `shared::arena::pool()`; the crypt and courtyard are retired), each with its own two **spawns** (White's, Black's) that the duelists start at, facing each other, built from the modular kit in `client/assets-src/` (layouts `assets-src/arenas/<name>.layout.json` → generated model + boxes `shared/arenas/<name>.json`): server and prediction collide with its boxes, hitscan and tracers stop at them, and the client hides the board in first person and draws the arena's toon `.glb` (box blockout while it loads; the older generated placeholder arena, #9/#28, is kept for tests) (ADR-0004). A dropped player keeps their seat in either phase and rejoins with a per-match token (ADR-0006, #15): a 60 s **away budget** per match (then forfeit; no result if both are away), the chess clock keeps running, a duel pauses. Each piece has a movement trait on Shift (#14: charge, double jump, diagonal dash, sprint, dash, blink) inside the shared movement step. Players may log in (#13, ADR-0009): REST auth, a Redis session token in `join`, progress (played, won, drawn, rating) written to PostgreSQL after each match; guests play as before. The menu (#47) is a site-style page set under one **Header** for guests and accounts: Play (the board preview and the Ready card: name, time-control chips, Enter arena; searching shows in the card), How to play and Settings (incl. the **Board theme**: five presets for the squares, frame, pieces, the UI colours (CSS variables set from `uiVars`) and the 3D world (sky, fog, lights, arena; kit arenas tinted by `kitColor`), #49, `client/src/render/theme.ts`); a logged-in player's menu is the player hub (#40): Home under the Play page (fresh stats from `GET /api/me`, last matches), the Profile page (record, rating graph) and History in the Header. Each finished match with an account in it is also written to the `matches` table in that transaction, with a `duels` row per decided duel (pieces, arena, winner, healths, shots and hits; #39), and `GET /api/me/matches` (Bearer session token) returns the caller's match history (#31), `GET /api/me/matches/{id}` one of their matches with its duels. Shots draw travelling per-gun **tracers** (the own shotgun's pellets from the mirrored pattern), and impacts land when their tracer arrives: chips or dirt and a fading **shot mark** on the arena (surface from `surfaceAt`), a **hit burst** and body flash on the opponent; the own gun throws **casings** (#51, `client/src/render/effects.ts`, `streak.ts`). Every duel, chess and menu event plays a synthesised **sound cue** (#50, `client/src/audio/`: recipes, a pure `SoundDirector` turning match effects and per-frame edges into cues, a Web Audio `AudioEngine`; the opponent's gunshots and steps positional; the Settings volume). Snapshots and inputs travel as binary WebSocket frames (ADR-0010); every other message is JSON.

## Layout

- `server/`: Rust (tokio, axum, hecs). `gateway/` sockets, `game/` per-match tick loop, `services/` auth + matchmaking, `storage/` Postgres + Redis (both optional).
- `shared/`: Rust crate: chess model, wire protocol, movement step.
- `client/`: Vite + TypeScript + Three.js.

## Commands

- Server: `cargo run -p server` (port 3000)
- Client: `cd client && npm run dev` (port 5173, proxies `/ws`)
- Tests: `cargo test --workspace`
- Lint (CI fails on any finding): `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`
- Client unit tests (Vitest, pure modules in `client/src/audio` (cues, director, steps, the engine against a fake context) and `client/src/game` (incl. `clientFlow.ts`, the client stage machine), `client/src/net` (REST clients), `client/src/ui/text.ts`, `client/src/ui/hub.ts` (the menu Header) / `graph.ts` / `boardPreview.ts`, `client/src/render` palette / board themes (`theme.ts`, incl. UI colours and `uiVars`; `uiTheme.test.ts` checks `index.html`'s CSS; `scripts/kit-tint.test.ts` checks the tinted kit arenas) / toon materials / meshes without WebGL, shipped-model and arena-model-fits-boxes checks in `client/scripts`): `cd client && npm test`
- Client typecheck + build: `cd client && npm run build`
- Hitboxes (after changing the chess set): `cd client && node scripts/measure-hitboxes.mjs` (rewrites `shared/hitboxes.json` and its client copy `client/src/game/hitboxes.json`; `--check` only checks); `?hitboxes` in the page URL draws the opponent's hitbox in a duel
- Kit arenas (after changing a layout in `client/assets-src/arenas/` or a kit piece): `cd client && npm run optimize:models` (composes the model and regenerates `shared/arenas/<name>.json`); top-down map: `node scripts/arena-map.mjs ../shared/arenas/<name>.json`
- Placeholder arena model (after changing `shared::arena::placeholder()`): `cargo test -p shared write_placeholder_fixture -- --ignored`, then `cd client && npm run build:arena && npm run optimize:models`
- Infra: `docker compose up -d` (Postgres, Redis)
- Whole app in Docker (server serves the built client via `STATIC_DIR`): `docker compose --profile app up --build`
- Live dev in Docker, no rebuilds (source bind-mounted; Vite hot reload on 5173, server recompiles on `server/`/`shared/` changes via cargo-watch): `docker compose --profile dev up`
- Production stack (Postgres/Redis private, restart, volumes; secrets in git-ignored `.env.prod`, template `.env.prod.example`): `docker compose -f docker-compose.prod.yml --env-file .env.prod up -d --build`

## Rules

- Server is authoritative: client sends inputs only, never positions or outcomes.
- `shared/src/protocol.rs` ↔ `client/src/net/protocol.ts` `shared/src/movement.rs` ↔ `client/src/game/movement.ts` (the motion state step, ADR-0007) the aim maths in `server/src/game/duel.rs` ↔ `client/src/game/aim.ts` the shot-vs-box and shot-vs-ramp maths (`ray_box`, `ray_ramp`, `obstacle_distance`) in `server/src/game/duel/combat.rs` ↔ `client/src/game/arena.ts` (`rayBox`, `rayRamp`, `ownTracerLength`), the ramp surface `shared::arena::Ramp::surface` ↔ `rampSurface` in `client/src/game/arena.ts`, the duration-to-ticks helper `shared::ticks_at`/`ticks` ↔ `ticksAt`/`ticks` in `client/src/net/protocol.ts` (and `TICK_RATE_HZ` on both sides), the binary snapshot/input codec `shared/src/wire.rs` ↔ `client/src/net/wire.ts` (golden bytes in `shared/wire/fixtures.json`), the weapon step per input frame (`Duelist::step_weapon` in `server/src/game/duel/combat.rs`) ↔ `WeaponModel.step` in `client/src/game/weapon.ts`, square ↔ world mapping in `shared/src/chess.rs` (`world_center`) ↔ `client/src/render/meshes.ts` (`squareCenter`), and the display-name rules in `server/src/services/auth.rs` (`guest`) ↔ `client/src/game/name.ts` (`validateName`, kept in step modulo the noted Unicode drift, plan interface D2), the match-history entry JSON `HistoryEntry` in `server/src/services/history.rs` ↔ `client/src/net/history.ts` (`HistoryEntry`, `parseHistory`; REST, not part of the protocol files), the profile JSON `AccountProfile` in `server/src/services/accounts.rs` ↔ `client/src/net/profile.ts` (`Profile`, `parseProfile`; REST), and the time-control presets `shared/src/time_control.rs` ↔ `client/src/game/timeControl.ts` (same literal list asserted on both sides), and the shotgun's pellet pattern (the shotgun branch of `spread()` in `server/src/game/duel/combat.rs` and the shotgun's `pellets`/`spread_deg` in `shared/src/weapons.rs`) ↔ `shotgunPattern`, `SHOTGUN_PELLETS`, `SHOTGUN_SPREAD_DEG` in `client/src/game/aim.ts` (fixture `shared/weapons/shotgun_pattern.json`; rewrite it with `cargo test -p server write_shotgun_pattern_fixture -- --ignored`) are mirrored by hand. Change both together (ADR-0002). The generated hitbox table `shared/hitboxes.json` ↔ `client/src/game/hitboxes.json` is test-guarded (byte-identical and current, `client/scripts/hitboxes.test.ts`; rerun the hitbox command above). The arena layout `shared::arena::placeholder()` ↔ `shared/arenas/placeholder.json` ↔ the arena model is test-guarded (rerun the arena model command above); the wall test in `client/scripts/build-arena.mjs` (`kind`) ↔ `buildArena` in `client/src/render/meshes.ts` is by hand.
- Match state is owned by its task; reach it through `MatchCommand`, never shared locks.

## Agent skills

### Issue tracker

Issues tracked in GitHub Issues (`Vareja0/fps_chess`) via `gh` CLI. See `docs/agents/issue-tracker.md`.

### Triage labels

Default five canonical labels: `needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`. See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: one `GLOSSARY.md` + `docs/adr/` at repo root. See `docs/agents/domain.md`.
