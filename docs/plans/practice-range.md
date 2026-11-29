# Plan: Practice range

Issue: #73. Relies on [GLOSSARY.md](../../GLOSSARY.md) (**Practice range**, **Target dummy**, **Weapon**, **Trait**, **Arena**, **Arena pool**, **Health**, **Accuracy**, **Header**, **Duel countdown**, **Time limit**) and [ADR-0014](../adr/0014-practice-range-runs-on-the-server.md) (server-side), ADR-0001 (authoritative server), ADR-0002 (protocol mirrors), ADR-0007 (shared movement step), ADR-0010 (binary snapshots).

## Goal

From a **Practice** page in the Header, any player (guest or account) picks a piece and an arena and starts a solo session. They spawn alone with a **Target dummy**, and can move, use the trait, shoot and reload exactly as in a duel. A stats panel shows shots, hits, accuracy and time-to-kill. They leave whenever they like. The server runs it as a duel in practice mode (ADR-0014): the dummy never shoots back, and nothing is rated or recorded.

## Out of scope

- Several dummies, dummies that shoot, scripted courses, a moving player-shaped bot with AI.
- Saving or comparing stats (they reset on leaving).
- Rejoining a practice after a dropped socket.
- Practice without a server connection (ADR-0014).

## Decisions

| # | Decision |
|---|---|
| D1 (Q1) | **Server-side solo duel** (ADR-0014). A practice task per session, like a match task but with no chess: it owns one `Duel` in practice mode, ticks it at `TICK_RATE_HZ`, and talks to its session through a `SessionEvent` channel and a command channel. |
| D2 (Q2) | **One dummy, two modes**: `static` (the default) and `strafe`. The client toggles with key **M** (a fixed key, not rebindable: it is not one of the seven duel keys of #66), which sends `set_practice_mode {mode}`. The dummy never fires. |
| D3 (Q3) | **No countdown, no time limit.** The fight runs at once and until the player leaves. `Duel` gets `practice: Option<PracticeState>` (mode, down-until, stats). `Duel::practice` sets `fight_at = now` (no aim-only phase), `ends_at = None`, `time_left = ZERO`, net ids 1 (player) and 2 (dummy). `ticking()`, `deadline()`, `due()` and `view()` branch on `practice.is_some()`: `ticking()` true, `deadline()` `None`, `due()` always `None`, `view()` reports `time_left` 0 and `countdown` 0; `runs()` stays 1. `away()` and `back()` are never called for a practice (a dropped socket ends it). When the dummy's health reaches 0 it is **down** for `DUMMY_RESPAWN` = 2 s, then it comes back at full health at its spawn, in the current mode. |
| D3b | **Combat in practice mode.** `Combat` gains `practice: bool` and a per-duelist `down: bool`. In practice: `winner` is never produced (the step's `outcome` is always `None`), and a duelist reaching 0 health is marked `down` and reported once in the step (`step.downed: Option<DuelRole>`). A shot at a `down` target is not hit-tested at all (no rewind, `hit` false, no `hits` count, its tracer length is the obstacle distance), whatever its `view_tick`, so lag compensation can never hit a downed dummy. Shots still count while it is down (they are the player's shots). `Combat::revive(role)` sets full health, clears `down` and clears that duelist's rewind history (so a later shot cannot rewind into the old body). Damage of the killing tick is applied as today (every pellet of a pull, and later frames of that tick, may still hit before the `down` mark, which is set after the damage loop). While down: `Duel` queues no dummy frames and clears the dummy seat's `pending`; its `Transform` is frozen; it is left out of `entities()` (so out of the snapshots); and `Combat::tick` skips the history push for a `down` duelist. `down_until = now + DUMMY_RESPAWN`; at the start of the first tick with `now >= down_until` the dummy respawns: `Combat::revive`, its `Transform` at its spawn at rest facing the player's spawn, a fresh `PoseState`, the strafe direction reset to +1, `pending` cleared (its `ack`/`budget` keep counting). The dummy's weapon is never fired, so its magazine and reload never matter. |
| D4 (Q4) | **Stats**, from the duel's own counters: `shots` and `hits` are the player's (`Combat::shot_count`, every shotgun pellet counted, as for **Accuracy**); accuracy = hits ÷ shots, shown as a whole percent (none while shots = 0). **Time to kill**: from the `now` of the tick of the first hit the dummy takes after it (re)spawns to the `now` of the tick it reaches 0, in ms (a kill by the first hit is 0 ms); `last_ttk_ms` is the latest one, `best_ttk_ms` the lowest. All reset when the session ends; nothing is stored. |
| D5a | **Client stages and screens.** The Practice page is stage `menu`, screen `practice` (a new `Screen` and `HeaderItem`, in `hub.ts`'s `page()`, `FULL_PAGES` and the guest and account item lists, after `menu`). Start practice → stage `practiceStarting`, screen `practice`, Header locked (`locked` is `screen === "matchmaking" \|\| stage-starting`; `header()` gains the flag); `practiceStarted` → stage `practice`, screen null; leaving or `practice_ended` → stage `menu`, screen `practice`. In `practiceStarting`, `authFailed` → the usual expired path but back on screen `practice`; an `error` message (`unknown arena`) → stage `menu`, screen `practice`, note `Couldn't start practice`; a socket close → screen `practice`, note `Connection lost`. `welcome` is ignored as for `join`. |
| D5 (Q5) | **Practice page in the Header** for guests and accounts (a new Header item "Practice" after "Play"): a piece picker, an arena picker (each arena of the **Arena pool**, plus "Random", the default) and **Start practice**. In practice the HUD shows a separate **Leave practice** button (one click, no confirm) under the stats panel; the match buttons (Resign, draw) stay hidden, since a practice has no match (changed during implementation: reusing Resign would have meant showing the hidden match bar and undoing its confirm timer). Esc only frees the pointer, as in a duel; it never leaves. Key **M** toggles the mode only while the pointer is locked in practice. Leaving returns to the Practice page. |
| D6 (Q6) | **You cannot die**; the session ends only by leaving or a dropped socket. A dropped socket ends it (the practice task stops when its session is gone) and the client returns to the Practice page with `Connection lost`. No rejoin. |
| D7 (Q8) | **The dummy is a pawn** (`Piece { color: Black, kind: Pawn }`, its hitbox and body), named `Target dummy`. The player plays their chosen piece as White, as the attacker; the dummy is the defender. |
| D8 (Q9) | **Dummy inputs** live in `Duel` (so the synchronous tests drive them): each practice tick, before the inputs are applied, `Duel` queues one frame for the dummy (`seq` counting up, `view_tick` the tick, `fire`, `reload`, `jump` and `ability` false). **Strafe**: the dummy faces the player's spawn and strafes perpendicular to the spawn-to-spawn line, `move_x = ±STRAFE_INPUT` with `STRAFE_INPUT = 0.625` (5 m/s of the shared step's 8 m/s at steady state; tests assert 4–6 m/s once up to speed), through the shared movement step (it collides like a player). It turns around at ±3 m from its spawn along that line, or early when blocked by cover: once its horizontal speed has reached 0.5 m/s in the current direction, a later tick below 0.5 m/s turns it (so the acceleration after a mode switch or a respawn never flips it). Static: zero movement input, facing the player's spawn. |
| D9 (Q10) | **Respawn**: only the dummy is reset (health, position at its spawn, motion at rest). The player keeps position, ammo, reload and trait cooldown. |
| D10 (Q11) | **HUD**: the duel HUD as in a duel (health, ammo, reload, trait chip, crosshair, hit markers); the duel timer, the countdown and the duel tally are hidden; a stats panel shows `Shots`, `Hits`, `Accuracy`, `Last kill`, `Best` (`—` when none; times as `1.24 s`). The dummy's name tag is `Target dummy`. |
| D11 (Q12) | **Protocol** (shared `protocol.rs` ↔ `client/src/net/protocol.ts`, ADR-0002). Client → server: `{"type":"start_practice","name":…,"token"?:…,"piece":"rook","arena":"crossroads"}`, a first message like `join`: the gateway `identify`s it (a bad token → `auth_failed`), sends `welcome`, then starts the practice under that display name (`arena` null or absent = random from the pool; a name not in the pool → `error {"unknown arena"}`, nothing starts); `{"type":"set_practice_mode","mode":"static"\|"strafe"}`; `{"type":"leave_practice"}`. Server → client: `{"type":"practice_started","piece":"rook","arena":"crossroads"}`, then one duel-phase `match_state` (`board` empty, `side_to_move` White, `clocks` 0/0 with `running` none, `legal_moves` empty, `draw_offer`, `check`, `last_move`, `opponent_away_ms` none; the phase's `time_left_ms` 0, `countdown_ms` 0, `waiting_for` and `grace_ms` none), then binary snapshots each tick as in a duel; `{"type":"practice_stats","shots":n,"hits":n,"last_ttk_ms":n\|null,"best_ttk_ms":n\|null}` after every tick that changed them, and once right after `practice_started` (all zero / null); `{"type":"practice_ended"}` in answer to `leave_practice`. No `match_started`, no rejoin token, no `match_ended`, no `duel_ended`. |
| D12 (Q13) | **Only from Idle.** `start_practice` from the gateway's Idle state. It joins `Join`, `CreateInvite`, `JoinInvite` and `Rejoin` in every first-message site of `session.rs` (`begin`, the Idle, GameOver and `LeavingGameOver` arms (`pending` holds it), the "already joined" arm, `to_command`), so from the game over screen it behaves like Play again (leave rematch first). The `Practicing` state is in `next_event` and `close()` (closing drops the command sender, which stops the task). While practicing, `join`, `create_invite`, `join_invite`, `rejoin` and `start_practice` get `error {"already joined"}`. The gateway's new state `Practicing { events, handle }` routes `input` and `set_practice_mode` to the task; other match messages are ignored (as today for a session outside a match), `leave_queue` gets the existing `not queued` error, and `leave_practice` / `set_practice_mode` outside `Practicing` are ignored. `leave_practice` in `Practicing`: the gateway sends `Leave` to the task, sets Idle at once and sends `practice_ended` itself. The task's event channel closing in `Practicing` (`on_event(None)`, the task gone) → Idle and `practice_ended`, not `exhausted()`'s match-vanished reply. `State::Practicing` has arms in `next_event`, `forward` (snapshots and messages pass through), `on_event`, `exhausted` and `close`. `PracticeHandle` exposes `closed()` (its command sender's `closed()`), used by T7. No global cap. |
| D13 (Q14) | **Pickers**: six piece cards, each `<Piece>: <weapon> · <trait>` (`Rook: Assault rifle · Sprint`, names from `ui/text.ts` `weaponName`/`traitName`, the piece → weapon mapping of `shared::weapons::weapon_for` mirrored as a client constant, `PRACTICE_WEAPON`, by hand; the Docs slice adds it to the CLAUDE.md = AGENTS.md Rules mirror list). The last piece and arena are stored in localStorage (`practicePiece`, `practiceArena`), defaults pawn and Random. |
| D14 | **Client reuse.** `ClientMatch` handles `practice_started` like `match_started` minus the rejoin token (side White, opponent name `Target dummy`, `practice = true`), so the duel-phase `match_state` enters first person exactly as a duel. `enterDuel` takes the opponent name from `practice_started`; the view passes `practice` so no draw or resign-confirm controls show. `practice_ended` leaves first person. `leaveDuel` and `reset` clear `practice`, and `socketClosed` does not arm a rejoin while `practice` is true. `practice_started` always comes before the duel `match_state` (the server sends them in that order). The flow has a new stage `practice` (screen null while playing). |
| D15 | **Glossary terms** **Practice range** and **Target dummy**: added. |

## Expected behaviours (tests)

Duel in practice mode (`server/src/game/duel/tests.rs`, synchronous with `Instant`s, like the existing duel tests):

- **D1** `Duel::practice(piece, arena, now)`: the player is the attacker (White, its piece), the dummy the defender (Black pawn, name `Target dummy`); `view(White, now)` has `countdown` 0 and no time limit (`time_left` 0, `deadline()` `None`); the first `tick` already lets the player fire (no aim-only phase).
- **D2** Shooting the static dummy to 0 health → `tick` returns a snapshot (never `Tick::Over`); the dummy is absent from the next `DUMMY_RESPAWN` of snapshots; shots during that time hit nothing (`hit: None`), also shots whose `view_tick` is from before the kill (up to `MAX_REWIND_TICKS` old); after it the dummy is back at its spawn with full health, and a shot with a `view_tick` from while it was down does not hit its old body.
- **D3** The player's ammo, position and trait cooldown are unchanged by a respawn.
- **D4** Stats: `practice_stats()` counts the player's shots and hits (a shotgun pull counts every pellet); `last_ttk` = time from the first hit to the kill; `best_ttk` = the lowest over two kills; both `None` before a kill.
- **D5** Strafe: after `set_mode(Strafe)` the dummy moves along the perpendicular at about 5 m/s, turns at ±3 m (once per run past the reach; it brakes beyond it, so its offset never exceeds 3.5 m), and turns early against a wall (an arena with a box 1 m to its side: it reverses before 3 m). Static: its position does not change.
- **D5b** Switching to strafe from rest: the dummy accelerates and keeps its first direction (no immediate flip).
- **D5c** A shotgun pull that overkills the dummy reports `downed` once, and `hits` counts only the pellets that hit before the down mark.
- **D6** The dummy never fires (no shot from the defender in any snapshot).

Practice task and gateway (`server/src/game/practice.rs` tests with paused time; `server/src/gateway/mod.rs` real sockets):

- **T1** `start_practice {piece:"rook", arena:"crossroads"}` → `practice_started {piece:"rook", arena:"crossroads"}`, `practice_stats` (zeros), a duel `match_state` whose phase has the rook as attacker and a pawn defender in Crossroads, then snapshots.
- **T2** `arena` absent → `practice_started` names one of the pool's arenas; `arena:"nowhere"` → `error {"unknown arena"}`, and the socket can still `join`.
- **T3** Inputs move the player (a snapshot shows the player's entity moved) and firing at the dummy yields `practice_stats` with `shots` and `hits` > 0.
- **T4** `set_practice_mode {mode:"strafe"}` → the dummy's position changes across snapshots.
- **T5** `leave_practice` → `practice_ended`; snapshots stop; the socket can `join` the queue.
- **T6** While practicing, `join` → `error {"already joined"}`; `start_practice` likewise.
- **T7** The socket closes → the practice task stops (its command channel's receiver is dropped: the test observes the task's `JoinHandle` finishing, or the handle's `closed()`).
- **T7b** `start_practice` with a bad token → `auth_failed`, no `welcome`, the session stays Idle (it can `join`).
- **T8** No match is recorded: a practice never calls `record_result` (no `db` is handed to it; asserted by construction: `Practice::spawn` takes no storage).
- **W1** Wire shapes of the five messages, both sides (shared test + TS test with the same literals).

Client match (`clientMatch.test.ts`):

- **C1** `practice_started` then a duel `match_state` → `enterDuel` with my piece the chosen one and opponent a black pawn; `practice` true; the opponent name is `Target dummy`.
- **C2** `practice_stats` → an effect `{type:"practiceStats", shots, hits, lastTtkMs, bestTtkMs}`.
- **C3** `practice_ended` → `leaveDuel` and `{type:"practiceEnded"}`.
- **C4** In practice the duel HUD has no timer: `ClientMatch` sets the duel HUD's `timer` to `""` and `urgent` false whenever `practice` is true (the server's `time_left_ms` 0 is not shown as time over), and its buttons are `hidden`, and the practice `match_state` (empty board, no `last_move`) shows no outcome panel.
- **C5** A snapshot without the opponent entity (the dummy down) is handled: no enemy health shown, nothing thrown.
- **C6** `socketClosed` in practice does not mark a rejoin; `practice_ended` / `reset` clear `practice`.

Client flow (`clientFlow.test.ts`):

- **F1** `openPage {page:"practice"}` from the menu → screen `practice`; stored piece and arena (or defaults) in the view.
- **F2** `startPractice {piece, arena}` → sends `start_practice` (when the socket is open; else reconnect and send on open), persists the choice, stage `practice` waiting.
- **F3** `practiceStarted` → stage `practice`, screen null.
- **F4** `practiceStats` → the view's stats; accuracy text derived in `ui/text.ts` (`practiceStatsText`: `Accuracy 50%`, `—` when no shots; `1.24 s`).
- **F5** `leavePractice` → sends `leave_practice`; `practiceEnded` → screen `practice`, stats cleared.
- **F6** socket closed in `practice` → screen `practice`, note `Connection lost`, stats cleared.
- **F7** `setPracticeMode` toggles `static`/`strafe` and sends `set_practice_mode`; the view shows the mode.
- **F8** The Header lists `Practice` for guests and accounts (`hub.test.ts` item lists for both updated), and is locked in `practiceStarting`.
- **F9** In `practiceStarting`: an `error` → menu stage, screen `practice`, note `Couldn't start practice`; `authFailed` → expired note, screen `practice`; socket close → `Connection lost`.

Pure helpers:

- **H1** `PRACTICE_WEAPON` maps each piece kind to `shared::weapons::weapon_for`'s weapon; the test lists the six literal pairs: pawn pistol, knight shotgun, bishop smg, rook assault_rifle, queen heavy, king assault_rifle.
- **H2** `practiceStatsText` (see F4).

Manual (browser): each piece and arena starts; M toggles strafe; the dummy falls and respawns; Leave practice returns to the page; stats look right.

## Edge cases and errors

- `start_practice` while the socket is closed: the flow reconnects and sends it on open (as `join`).
- Leaving while the dummy is down: fine, the task just stops.
- A flood of `set_practice_mode`: each applies on the next tick; harmless.
- **No idle limit**: a practice runs until its socket closes or it is left. The client sends an input frame every duel tick while the tab is open, so a no-input timeout would not fire anyway; accepted (ADR-0014: no cap).
- `practice_stats` arrives on every shot: the client only updates the panel (no toast, no sound, no log).
- The player's inputs follow the duel's input budget and queue limits (unchanged `Duel` code).
- Snapshots use the same reserve rule as the match (a full session queue just drops them).

## Affected files and interfaces

- `server/src/game/duel/mod.rs` (+ `combat.rs`): `Duel::practice`, `set_mode(PracticeMode)`, `practice_stats() -> PracticeStats`, the down/respawn logic; `Combat::revive(role)`.
- `server/src/game/practice.rs` (new): `Practice::spawn(session_id, name, piece, arena, tx) -> PracticeHandle`; commands `Input`, `SetMode`, `Leave`.
- `server/src/gateway/session.rs`: `State::Practicing`, routing (D12).
- `shared/src/protocol.rs`, `client/src/net/protocol.ts`: D11 messages, `PracticeMode`.
- `client/src/game/clientMatch.ts`: D14. `client/src/game/clientFlow.ts`: stage, events, commands, persisted keys. `client/src/game/practice.ts` (new): `PRACTICE_WEAPON`. `client/src/ui/text.ts`: `practiceStatsText`. `client/src/ui/hub.ts`: Header item. `client/src/ui/menu.ts`, `client/index.html`: the Practice page. `client/src/ui/hud.ts`: stats panel, Leave practice, no timer. `client/src/main.ts`: key M, dispatch of the new messages, storage.
- Docs: `docs/game-design.md` (Practice range section), `docs/architecture/README.md` (match/practice and gateway rows), `CLAUDE.md` = `AGENTS.md`.

## Slices

`server` is a bin crate: the practice `Duel` API lands with its caller (the task and the gateway).

1. **Server end to end**: protocol messages (W1, both sides: `protocol.rs` and `protocol.ts` with their shape tests, ADR-0002), `Duel` practice mode (D1–D6), the practice task, the gateway state (T1–T8). Commits in order, each clippy-clean: (a) all production code (incl. stats emission, `set_practice_mode` routing, `PracticeMode` and every new `ClientMessage` variant constructed, so nothing is unused) with D1, T1, W1; (b) D2–D6; (c) T2–T8.
2. **Client match, flow and helpers**: C1–C6, F1–F9, H1, H2. `main.ts` gets no-op cases for the new effects and commands (its switches have no exhaustiveness check); the `practice` `Screen` and `HeaderItem` types land here, but the Header item itself (and F8's item-list assertions) lands in slice 3 with the page, so no blank page is ever reachable.
3. **Client UI**: the Header item (F8), Practice page, stats panel, Leave practice, key M; `npm run build`; manual checks.
4. **Docs**: `docs/game-design.md`, `docs/architecture/README.md`, and `CLAUDE.md` = `AGENTS.md` (the Current code paragraph and the `PRACTICE_WEAPON` mirror in the Rules).
