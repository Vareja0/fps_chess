# Architecture

![Overview](overview.png)

Three tiers: browser client, one Rust server process, and backing stores.

> Each match is a two-player state machine ([game-design.md](../game-design.md), ADR-0004): turn-based chess
> with clocks, and a capture switches to a real-time duel on the fixed tick, in the arena with collision
> and cover (#9; weapon tiers #8).

## Browser (client/)

| Box in diagram | Code | Role |
| --- | --- | --- |
| Rendering (Three.js) | `client/src/render/scene.ts`, `meshes.ts`, `toon.ts`, `palette.ts` | Board view: orbit camera (no pan; saved and restored around duels), one persistent mesh per piece with 200 ms slides, square highlights (check, selection, last move, move targets), ray-cast picking. First-person camera in duels with the weapon's gun model (`render/guns.ts`: models from `client/public/models/guns/`, toon-coloured, turned and scaled to each weapon's length; the placeholder box until a model loads, and for the SMG until #24; camera child, kicks on each shot); the opponent drawn as its piece model scaled to the 1.8 m hitbox (`?hitboxes` draws the hitbox over it, `render/hitboxOutline.ts`); in first person the board (tiles, frame, pieces, highlights) hides and the arena group shows instead: floor plus one box per `Aabb` from the duel phase, walls in the frame colour, cover in light wood (`scene.setArena`, cached by arena name). Cartoon look: toon materials with a 3-step gradient (`toon.ts`), flat colours (`palette.ts`), `OutlineEffect` outlines (highlights and board tiles opt out); the squares are 64 toon tiles (`meshes.ts`) on top of the model's board frame. Board frame (node `board`) and pieces (nodes `piece_<kind>_<color>_NN`) come from `client/public/models/chess-set.glb` (textures stripped, then compressed from `client/assets-src/` by `npm run optimize:models`, which also builds the gun models; credits in `client/assets-src/CREDITS.md`), scaled so a model square matches `SQUARE_SIZE`; board surface sits at y = 0 |
| Local prediction | `client/src/game/firstPerson.ts`, `prediction.ts`, `interpolation.ts`, `movement.ts` | One `FirstPerson` per duel (pure, Vitest; plan first-person) owns the own player's prediction, camera feel and landing dust, the opponent's interpolation, the duel's arena, weapon and trait, and turns own shots and impacts into draw data; `main.ts` creates it on entering a duel and drops it on leaving. Predict own player's motion state on the 60 Hz tick (one frame every running-duel tick, neutral while the pointer is unlocked), colliding with the duel arena's boxes (`predictor.setArena` on the duel phase, idempotent), reconcile from the snapshot's full motion state, `cameraFeel.ts` adds cosmetic bob / landing dip / strafe roll / FOV kick, draw it between its last two ticks (smoothing, `fixedStep.ts`); interpolate remote entities on the server's tick timeline, an adaptive 50–150 ms in the past (plan adaptive-interpolation) |
| Client match | `client/src/game/clientMatch.ts` | Pure (Vitest): the client's view of its match. Server messages in, effects out (enter/leave the duel, resume, outcome panel, damage flash, hit marker, enemy tracers, toast, game over) plus a per-frame view (status line, duel HUD, draw buttons). Owns duel start/pause/resume/rejoin/end, healths, the local weapon model. `main.ts` is its adapter to scene, HUD, prediction and the socket |
| Client flow | `client/src/game/clientFlow.ts` | Pure (Vitest): the **Client stage** machine (menu, queued, splash, in match, rejoining, game over), the login, the hub page fetches and their late answers, the rejoin retries and the stored choices. Events in (UI, socket, server lifecycle messages, ClientMatch's start / duel / game over effects, timers, fetch answers), commands out (send, reconnect, persist, timers, fetch, reset) plus a view `Menu.render` draws. `main.ts` is its adapter |
| Board-view logic | `client/src/game/selection.ts`, `promotion.ts`, `boardDiff.ts` | Pure, unit-tested (Vitest): click → select / propose / promotion choice, when a state change clears the selection, which pieces slide |
| UI and assets | `client/src/ui/`, `client/src/assets/loader.ts` | HUD: status line with live clocks (board view), duel HUD (matchup, timer, health bars, weapon and ammo), click-to-fight overlay, damage flash, outcome panel after a duel (`ui/outcome.ts`), buttons (resign, draw), toast, promotion and game-over panels; `ui/text.ts` (pure) holds the wording. glTF loading from `VITE_ASSETS_URL` (CDN) or `/models` in dev |

`client/src/input/controls.ts` turns pointer-lock mouse + WASD into one `InputFrame` per tick.
`client/src/net/` holds the WebSocket wrapper and the TypeScript mirror of the protocol.

## Transport

WebSocket at `/ws`, JSON messages tagged by `type`; snapshots and inputs as compact binary frames (ADR-0010). WebTransport is a later option (ADR-0003).
Vite proxies `/ws` in dev so the client always uses a same-origin URL.

## Server (server/)

| Box in diagram | Code | Role |
| --- | --- | --- |
| Gateway (axum + sessions) | `server/src/gateway/` | `/health`, `/ws` upgrade, `GET /api/invites/{code}` (the public **Invite preview**, #84); one task per socket. A session is Idle, Queued (after `Join`, replies `Welcome`), Rejoining (after `Rejoin`), in a match (after the match sends it `Assigned`), on the game over screen (after `MatchEnded`: it keeps the finished match's event channel and routes the rematch messages to it) or leaving it (Main menu or Play again sent `LeaveRematch`; a Play-again `Join` waits for `RematchClosed`, and a rematch's `Assigned` arriving first wins and drops it); each `Join` gets a fresh event channel, a rematch reuses the old one; every `MatchStarted` registers its rejoin token with the matchmaker |
| Match (phases, clocks, FPS tick) | `server/src/game/` | A **Practice range** session is its own task (`game/practice.rs`, ADR-0014): one practice-mode `Duel` against the **Target dummy**, no chess, nothing recorded. One tokio task per match with two seats (white, black), owning a `ChessGame` (`server/src/rules/`). Chess phase is event-driven: `ProposeMove` → `MatchState` / `MoveRejected`, chess clocks with an exact flag timer, resign and draw offers. A capture starts a duel: player bodies spawn into a hecs world and the fixed `TICK_RATE_HZ` = 60 tick runs only then, sending snapshots (keeping 8 queue slots free for state messages: ≈ 133 ms of snapshots at 60 Hz, ample for rare state messages). A capture's fight lives behind one module, `duel/` (`Duel`): it owns the combat rules (`duel/combat.rs`: each piece's weapon from `shared/src/weapons.rs`, seeded spread, hitscan stopped by cover and the floor, magazine and reload, health, outcome), the 60 s time limit, pause and grace per duelist, the duelists' bodies (hecs world) and inputs; time is passed in, so it is tested synchronously (`duel/tests.rs`). The match feeds it inputs and away/back events, asks it what is due, ticks it, sends `DuelEnded` and applies the outcome to the board. `Rejoin` with the seat's token takes the seat back (ADR-0006). Start: `Assigned(side)`, `MatchStarted { rejoin_token }`, `MatchState`; end: `MatchEnded { result }` (leaving in the chess phase forfeits). With both seats connected the same task then stays on, for 30 s from game over, as the finished pairing's **Rematch** coordinator (`RematchAvailable`, one open `RematchOffered`, `RematchClosed`; an old token's `Rejoin` is rejected): an accepted offer spawns a fresh `Match` on the same session channels with sides swapped, a new id and tokens and the same time control, and the old task exits. Every start waits for queue room for its whole announcement before White's clock starts |
| Chess rules | `server/src/rules/` | `ChessGame`: legal moves, capture detection, applying quiet moves and duel-resolved captures (failed captures, exposed king, king capture), results. Wraps `cozy-chess` (ADR-0005). Used by the match (#5) |
| Services (auth, matchmaking) | `server/src/services/` | Accounts (argon2id passwords in PostgreSQL, session tokens in Redis, REST signup/login under `/api/auth`, ADR-0009, with attempt limits counted in Redis per username and client IP, ADR-0013; account settings under `/api/me`: password change, log out everywhere, deletion, with session tokens indexed per account in Redis); the public leaderboard (`GET /api/leaderboard`, non-provisional accounts ranked by rating) and guests; progress (Glicko-2, ADR-0012) recorded when a match ends; in-memory FIFO queue that pairs players two at a time into a new match (never one account with itself), side by coin flip; private match **Invite**s (8-character codes, single use, 10 min, the host told when one expires) that pair a host with the friend holding the code the same way; issues each seat a rejoin token and keeps a weak token → match registry |

`server/src/storage/` connects to PostgreSQL and Redis when `DATABASE_URL` / `REDIS_URL` are set, otherwise runs without them.

## Shared (shared/)

Rust crate used by the server and mirrored by hand in the client:

- `chess.rs`: `Board`, `Piece`, `Square`, square-to-world mapping (`SQUARE_SIZE`)
- `protocol.rs`: `ClientMessage`, `ServerMessage`, `InputFrame`, `EntityState`
- `arena.rs`: the duel arena as axis-aligned boxes (`Aabb`, `Arena`, `placeholder()`), used by the server's collision and hitscan and sent in the duel phase, so the client never mirrors a layout by hand
- `movement.rs`: the deterministic motion state step (`pos`, `vel`, `on_ground`; acceleration, friction, jump, always-on gravity) colliding with the arena's boxes, used for both authority and prediction (ADR-0007)
- `weapons.rs`: the weapon tier table (server-only data; clients get `WeaponView`s in the duel phase, so it is not mirrored)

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
