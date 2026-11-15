# Plan: game interface — menu, name, matchmaking, settings, game over

Issue: #23. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Menu**, **Display name**, **Settings**, **Game over screen**,
**Queue**, **Rejoin**, **Result**), [ADR-0002](../adr/0002-threejs-client-with-hand-mirrored-protocol.md),
[ADR-0006](../adr/0006-rejoin-by-per-match-token.md), plans [duel-view](duel-view.md), [cartoon-look](cartoon-look.md).

## Goal

Screens around the match, in the toon style: a main menu (title, name entry, Play, How to play, Settings), a
matchmaking screen with elapsed time and a working Cancel (new `leave_queue` message), a 2 s match-found splash,
settings applied live in duels (sensitivity, invert Y, FOV; volume stored), and a game over screen with the duel
tally and Play again / Main menu. Rejoin after a reload skips the menu.

## Out of scope

In-match pause/Esc menu; credits/attribution screen; HUD redesign (#22); accounts and unique names (#13); sounds
(volume is stored inert); spectating/rematch.

## Decisions

| # | Decision |
| --- | --- |
| D1 | **Cancel** (Q1): new unit variant `ClientMessage::LeaveQueue` (`{"type":"leave_queue"}`). The guard test `clients_cannot_report_hits` gains the variant; `to_command` maps it to `None`. The session arm sits above the `InMatch` catch-all and handles it only in `State::Queued`, and only transitions on a real removal: `Matchmaker::leave` starts returning `bool` (true = a seat was removed). `true` → `matchmaker.leave`, then `State::Idle` (Play may `join` again on the same socket). `false` means the seat was already paired (pairing happens synchronously inside `Matchmaker::join`, before `Assigned` reaches the session's channel) — the session stays `Queued`, the pending `Assigned` processes normally, and the flow converges to the splash. In any other state → `Error { message: "not queued" }`. TS mirror in `client/src/net/protocol.ts` (ADR-0002). No other wire change: the name still travels in `Join`; the duel tally is client-side. |
| D2 | **Names** (Q2, Q3): display-only, duplicates allowed. `validateName(raw)` in `client/src/game/name.ts` mirrors `auth::guest`'s charset and length, but rejects instead of stripping: trim Unicode whitespace → empty ⇒ error `Name can't be empty`; more than 24 code points ⇒ `Name must be at most 24 characters`; any code point outside `[\p{L}\p{N}_\- ]` (Unicode letter/number, space, `_`, `-`) ⇒ `Only letters, numbers, spaces, _ and -`; else `{ ok: true, name }` with the trimmed name. To keep the mirror honest, `auth::guest` trims **before** filtering and taking 24 (one line; existing tests stay green), matching the client's order. Residual drift, accepted: Rust's `is_alphanumeric` (= Alphabetic \| Nd \| Nl \| No) admits a few combining marks that `[\p{L}\p{N}]` rejects, so the client can refuse a name the server would keep (display-only, low stakes). The server still sanitizes as the backstop. The name field lives on the main menu, prefilled from `localStorage["fps-chess-name"]` or a fresh `player-${0..999}` suggestion; stored on Play. |
| D3 | **Menu look** (Q4): DOM screens. Markup and CSS live in `client/index.html` (the repo's UI style), coloured from PALETTE: cream `#f3e3b5` panels, `#5b3a29` frames, dark `#1a1a1a` outlines, chunky rounded buttons. (CSS can't import `palette.ts` — the hex values are hand-duplicated there; a palette change must touch `index.html` too.) The backdrop is the already-rendered boot scene (sky + the empty board, which the scene builds today) — no 3D menu work. New `client/src/ui/menu.ts` owns the screen elements (show/hide, input callbacks); `main.ts` owns transitions. The matchmaking screen replaces the pre-match status line; the in-match status line is unchanged. |
| D4 | **Splash** (Q5): on the `matchStarted` effect the token is stored first, then a full-screen splash `You are {White\|Black} vs {opponent_name}` shows for 2000 ms and `scene.startBoardView(side)` is deferred until it ends. The `matchStarted` effect gains `opponentName: msg.opponent_name` (one line in `receive`; `ClientMatch` already stores it, no protocol change). Board effects apply behind it; the overlay blocks input. If an `enterDuel` effect ever arrives during the splash, the splash is cancelled and the duel starts. Clock cost ≤ 2 s per side on a 10 min clock: accepted. |
| D5 | **Settings** (Q6): `client/src/game/settings.ts` — `Settings { sensitivity, invertY, fov, volume }`, defaults `{ 1, false, 75, 80 }`; ranges sensitivity [0.2, 2.0], fov [60, 100], volume [0, 100]. `loadSettings(raw: string \| null)` parses JSON, type-checks each field, clamps numbers into range, and falls back per-field on garbage; `serializeSettings(s)` writes it back. Stored at `localStorage["fps-chess-settings"]`, written on every control change. Applied live: `Controls.configure({ sensitivity, invertY })` and `scene.setBaseFov(fov)` (a private `baseFov`, default 75, used by `setView` where `BASE_FOV` was hardcoded). `leaveFirstPerson` deliberately keeps `BASE_FOV`: the field of view setting applies in duels only (the acceptance criterion), and the board view stays constant. The look maths move to pure `client/src/game/look.ts`: `LOOK_RAD_PER_PX = 0.0025`, `lookDelta(sensitivity, invertY, movementX, movementY) → { dyaw, dpitch }` (raw deltas), and `clampPitch(pitch)` clamping to ±(π/2 − 0.01) (`MAX_PITCH` moves there; `Controls` composes the two). Volume is stored only — inert until sounds exist. Settings are reachable from the main menu only. |
| D6 | **Game over** (Q7): `ClientMatch` tallies duels from `duel_ended` (winner role vs my role; every duel has a winner): the `gameOver` effect gains `record: { won, lost }`, `reset()` zeroes it. `hud.showGameOver(text, record, onPlayAgain, onMenu)` shows the result line and two buttons; the `Duels: {won} won · {lost} lost` line (`recordText`) shows only when `won + lost > 0`, so a match with no duels and the rejoin-failure screen (whose `reset()` zeroes the tally) don't show a meaningless `0 won · 0 lost`. Play again → straight into matchmaking via the same `queueUp` helper as menu Play (D8). Main menu → full client reset → main menu. The rejoin-failure path uses the same screen with `rejoinFailedText()`. |
| D7 | **Rejoin visuals** (Q8): boot with a rejoin token → a `Rejoining match…` screen instead of the menu, until `match_started` (the match resends it on rejoin) → splash → board. `rejoin_rejected` → the game over screen (D6). The in-match drop/retry flow is unchanged. |
| D8 | **Socket lifecycle** (Q9): the socket connects at boot as today; `join` is sent only on Play (with the validated name), through one helper both buttons use: `queueUp(name)` shows the matchmaking screen and starts its elapsed timer, then sends `join` — reconnecting first if `!conn.open`, in which case the `join` goes out on `onOpen` (queued intent — no dead-end for menu Play or Play again). Cancel → `leave_queue`, back to the main menu (and if the server already paired us, `MatchStarted` arrives and pulls us into the splash — D1). Socket closed while matchmaking → main menu with a `Connection lost` note. In-match drops keep the existing grace/auto-rejoin behavior. `Welcome` needs no special handling. |
| D9 | **Flow stays in the adapter**: the screen state machine lives in `main.ts` (as the rejoin/playAgain flow does today); only pure pieces get modules and tests: `name.ts`, `settings.ts`, `look.ts`, the duel tally in `clientMatch.ts`, and text helpers. The debug HUD, status line, draw buttons, toast, promotion panel, outcome panel and click-to-play overlay are untouched. `session.rs` stays testless like today (its `LeaveQueue` arm is two lines; `Matchmaker::leave` is already tested). |
| D10 | **Matchmaking timer**: `elapsedText(ms)` in `text.ts` — floor-based `m:ss` (count-up; `clockText` rounds up, which is wrong for elapsed time), driven by the existing rAF loop. |
| D11 | **How to play**: a static text screen reachable from the main menu with a Back button. Content, condensed from `docs/game-design.md`: the pitch (captures are 1v1 FPS duels; better piece = better gun), controls (click a piece, click a target; in duels WASD + mouse, R reload, Space jump), the weapon-tier one-liner (pawn pistol → queen LMG; king assault rifle), full health / 60 s limit / cover stops shots. No decisions live here — wording only. |

## Expected behaviours (test cases)

Server (Rust):

- L1. `{"type":"leave_queue"}` parses to `ClientMessage::LeaveQueue`; the guard test lists it (fails to compile otherwise); `to_command` maps it to `None`.
- L2. `Matchmaker::leave` returns `true` when it removed the seat and `false` when it didn't (not queued / already paired off).
- L3. `auth::guest` trims before truncating: a leading-spaced 25-code-point name keeps 24 visible characters (order matches `validateName`).

Session-level behavior stays manual (no harness, two-line arm): queued + `leave_queue` before pairing → out of the queue, `join` works again on the same socket; after pairing → the match stands (`Error "not queued"` may arrive first, then `MatchStarted` → splash); `leave_queue` in any other state → `Error "not queued"`.

Client (Vitest, node environment — no DOM):

- N1. `validateName`: `"  bob  "` → ok `"bob"`; `""`/`"   "` → empty error; 24 code points → ok, 25 → too-long error; `"<b>"` → bad-char error; `"José"` → ok; an emoji → bad-char error.
- S1. `loadSettings(null)` and garbage strings → defaults; `{"sensitivity":5,"fov":10,"volume":-1,"invertY":"yes"}` → `{ 2, 60, 0, false }`; `serializeSettings` → `loadSettings` round-trips.
- S2. `lookDelta`: sensitivity 1 / no invert, movement (100, 0) → dyaw −0.25, dpitch 0; sensitivity 2 doubles; invertY flips the dpitch sign. `clampPitch` bounds at ±(π/2 − 0.01).
- G1. Duel tally: a `duel_ended` I win then one I lose → the `gameOver` effect carries `{ won: 1, lost: 1 }`; `reset()` zeroes it; `duel_ended` with no duel phase in view doesn't count.
- G2. `recordText({ won: 2, lost: 1 })` → `Duels: 2 won · 1 lost`.
- M1. `elapsedText(0)` → `0:00`; `elapsedText(61_000)` → `1:01`.

Manual:

- Opening the page shows the main menu; nothing joins the queue until Play.
- Cancel leaves the queue (a later Play pairs again); the elapsed time counts up.
- The splash shows for ~2 s, then the board view.
- Sensitivity / invert Y / FOV apply in duels, live; volume persists.
- Game over shows the tally with Play again and Main menu; both work.
- Reload with a rejoin token → `Rejoining match…` → straight into the match; a stale token → the game over screen.
- How to play opens from the main menu and reads correctly.

## Edge cases

- **Cancel races the pairing** (D1): pairing is synchronous in `Matchmaker::join`, so `leave_queue` can arrive after the seat left the queue but before `Assigned` reached the session. `leave` then returns `false`, the session stays `Queued`, and `Assigned` → splash; the match stands (resign if unwanted). The client, having shown the menu on Cancel, must still enter the splash when `MatchStarted` arrives. No ghost match: the session never drops its event channel while a match may be live.
- **Reload during the splash**: the token is stored when `match_started` is received, before the splash delay — rejoin still works.
- **Reload during matchmaking**: no token exists yet → the main menu, as a fresh visit.
- **Duel tally is client-side**: a reload mid-match loses it (rejoin shows no tally): accepted.
- **Corrupt localStorage** (settings JSON, name) → defaults / a fresh name suggestion.
- **Server still sanitizes**: a hand-edited stored name can't inject markup (the UI sets `textContent` only; `auth::guest` strips regardless).
- **Play / Play again while offline** → reconnect, join on open (D8).
- **`Welcome.session_id`** stays unused by the client.

## Affected files

- `shared/src/protocol.rs` (`LeaveQueue` + tests), `client/src/net/protocol.ts` (mirror).
- `server/src/gateway/session.rs` (`LeaveQueue` arm), `server/src/services/matchmaking.rs` (`leave` returns `bool`),
  `server/src/services/auth.rs` (trim before truncating).
- `client/index.html` (menu/matchmaking/splash/settings/how-to/rejoining markup + CSS), `client/src/ui/menu.ts` (new),
  `client/src/ui/hud.ts` (game over record + Main menu button), `client/src/ui/text.ts` (`recordText`, `elapsedText`).
- `client/src/game/name.ts` (new), `client/src/game/settings.ts` (new), `client/src/game/look.ts` (new),
  `client/src/game/clientMatch.ts` (duel tally, `gameOver.record`, `matchStarted.opponentName`).
- `client/src/input/controls.ts` (`configure` + `lookDelta`/`clampPitch`), `client/src/render/scene.ts` (`setBaseFov`).
- `client/src/main.ts` (screen flow, `queueUp`, cancel, splash, game over / rejoin paths).
- Docs: `GLOSSARY.md` (done with this plan), `docs/game-design.md` (one line: a queued player can leave before being paired),
  `CLAUDE.md` (mirror line: `auth::guest` ↔ `client/src/game/name.ts`, kept in step modulo the D2 note).

## Implementation order

Each slice: tests first, all suites, clippy/fmt, `npm run build`, commit.

1. **Wire + server tweaks**: `LeaveQueue` in `protocol.rs` + `protocol.ts`; the session arm; `Matchmaker::leave -> bool` (+ L2);
   `auth::guest` trim-first (+ L3); guard test (L1). Rust suites green.
2. **Pure client modules**: `name.ts` (N1), `settings.ts` (S1), `look.ts` (S2), `recordText`/`elapsedText` (G2, M1).
3. **Menu, matchmaking, splash, how to play**: `index.html` + `menu.ts` + `main.ts` flow (menu at boot unless rejoining;
   Play → `queueUp`; `Welcome` → matchmaking; Cancel → `leave_queue`; `match_started` → splash → board). Manual checks.
4. **Settings screen**: settings markup, `Controls.configure`, `scene.setBaseFov`, live apply, persist on change.
5. **Game over, tally, rejoin screens**: `ClientMatch` record, `hud.showGameOver`, `Rejoining match…` screen, `rejoin_rejected` → game over, Play again / Main menu paths.
6. **Docs**: `docs/game-design.md` queue-leave line, `CLAUDE.md` mirror line.
