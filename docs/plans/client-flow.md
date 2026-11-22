# Plan: ClientFlow — deepen the client stage machine (#44)

Glossary: **Client stage**, **Menu**, **Player hub**, **Home**, **Profile page**, **History screen**, **Rejoin**,
**Session token**, **Game over screen**, **Time control**. No ADR (an internal client refactor; ADR-0002's mirror
rules are untouched — no wire change).

## Goal

Move the **Client stage** machine (menu, queued, splash, in match, rejoining, game over), the login, the hub page
fetches with their late-answer rules, the rejoin retries and the stored-choice decisions out of `client/src/main.ts`
into one pure, node-tested module `client/src/game/clientFlow.ts`:

```ts
new ClientFlow(stored: Stored)
flow.dispatch(event: FlowEvent, now: number): Command[]
flow.view(): FlowView
```

`main.ts` becomes the adapter: it turns DOM / socket / fetch / timer happenings into events, runs the commands, and
renders `view()` through `Menu.render(view)` and the HUD's game over screen. `Menu` loses its ~25 `show*` methods.

## Out of scope

- Board input (selection, promotion, pending move) and the first-person duel frame loop (candidates #4, #5 of the
  architecture review); `ClientMatch` itself is unchanged.
- Rejoining in the chess phase (#15). Settings and How to play content (their forms stay as they are; only which
  screen shows moves into the flow).
- Any wire or server change.

## Decisions

- **D1 Name**: module `ClientFlow`, file `client/src/game/clientFlow.ts` (+ `clientFlow.test.ts`). Glossary term
  **Client stage** (added).
- **D2 Beside ClientMatch, not around it**: `main.ts` still feeds every server message to `ClientMatch`. It feeds the
  flow only: socket open/close, `auth_failed`, `rejoin_rejected` (`welcome` stays a no-op, player-hub D16), and the `ClientMatch` effects
  `matchStarted`, `enterDuel` (ends the splash) and `gameOver`.
- **D3 Interface**: `dispatch(event, now) → Command[]` + `view()`. Time only through `now` (ms, `Date.now()`
  scale). No DOM, no `window`, no `fetch`, no storage inside.
- **D4 Stored choices in, persist commands out**: the constructor takes what the browser had stored
  (`Stored = { name: string | null; timeControl: string | null; auth: Auth | null; rejoinToken: string | null }`,
  raw; the flow validates: a name that fails `validateName` becomes a `player-NNN` suggestion from an injected
  `suggestName()`, the control goes through `storedTimeControl`). Every change to them is a
  `{ type: "persist", key: "name" | "timeControl" | "auth" | "rejoinToken", value: string | null }` command;
  `main.ts` maps keys to its existing storage keys (`fps-chess-name`, `fps-chess-time-control`, `fps-chess-auth` in
  localStorage, `fps-chess-rejoin-token` in sessionStorage). Unchanged values are not re-persisted (as
  `cacheProfile` today).
- **D5 Timers as commands**: `{ type: "startTimer", id: "splash" | "rejoin", at: number }` and
  `{ type: "cancelTimer", id }`; the adapter runs one `setTimeout` per id (starting one replaces the previous) and
  dispatches `{ type: "timer", id }` when it fires. The flow ignores a timer event that no longer applies.
- **D6 Fetches as commands**: `{ type: "fetch", request: FetchRequest }` with
  `FetchRequest = { page: "menu" | "profile" | "history"; half: "stats" | "recent" | "profile" | "graph" | "list";
  what: "profile" | "history"; limit?: number; token: string; seq: number }`; the adapter calls `fetchProfile` /
  `fetchHistory(token, fetch, limit)` and dispatches `{ type: "answered", request, result }`.
  - Home: `stats` = profile, `recent` = history limit 5. Profile page: `profile` = profile, `graph` = history
    limit 50. History screen: `list` = history, no limit. (Today's requests, unchanged.)
  - Three counters, one per page (`menu` = Home, `profile`, `history`); each open bumps its page's counter and both
    halves of that open share it (player-hub D11). `half` alone decides how an answer is stored; `what` only tells
    the adapter which endpoint to call.
- **D7 Late answers** (absorbs `answerAction` / `lateLogoutSteps`, same rules): an answer acts only if its `token`
  is the current login's; it renders only if its `seq` is the page's latest and that page is the screen showing
  (the flow knows its own screen; no DOM read). An expired answer (`401`):
  - current → log out + guest menu with the note `Login expired — play as guest`;
  - not current → log out, and: Queued with the join sent → `send leave_queue`; Queued with the join still waiting
    for the socket → drop it (never sent as a guest); Queued either way or on an account-only screen (Home,
    Profile, History) → guest menu with the note; anywhere else (How to play, Settings, splash, in match, game over,
    rejoining) → only the logout.
- **D8 One login-expired path**: `auth_failed` from the server (Queued) and every 401 above go through the same
  step: `persist auth null`, drop the queue state, guest menu with `Login expired — play as guest`.
- **D9 Login / logout inside the flow**: `{ type: "auth", kind, username, password }` event (Menu trims the
  username, as today) → ignored while `login.busy`; else `login.busy = true` +
  `{ type: "authenticate", kind, username, password }` command; the adapter calls `authenticate` and dispatches
  `{ type: "authAnswered", result }`: ok → persist auth, Home (which fetches); error → `login.error` = the text,
  busy off. `logout` event → `{ type: "logoutRequest", token }` command (fire-and-forget `logout(token)`),
  persist auth null, guest menu. **Intentional change:** today a login answer calls `showMenu` unconditionally;
  in stage Menu an `authAnswered` ok goes to Home whatever the screen (How to play, Settings included); an
  `authAnswered` ok arriving outside stage Menu still logs in (persist + `view.account`) but changes no
  screen and starts no Home fetch. A login completing while Queued: a join already sent stays a guest join; a join
  still waiting for the socket is sent with the new token (the flow reads the current login at send time). The
  password field is cleared by Menu when `view.account` turns non-null (it was cleared on success in Menu today).
- **D10 Opening Home fetches**: every time the menu screen is entered with an account (boot, login, back, Main
  menu, cancel, expiry never — it is a guest then) the flow emits Home's two fetches; Home shows the cached
  summary meanwhile (`stats` loading with the cached account in view). Profile and History fetch on open.
- **D10b Re-entry**: each open of a page resets its halves to loading (as Menu does today: `showCachedStats` blanks
  Home's recent list, `showProfileLoading` and `showHistoryLoading` blank theirs); Home's stats half shows the
  cached summary while loading. Old `ok` / `error` values are never shown on a new open.
- **D11 Fresh profile refreshes the cache**: a rendered `stats` / `profile` answer whose username, played, won or
  rating (all four `AccountSummary` fields) differ from the cached summary → persist the new auth (same token) and update `view.account`.
- **D12 Queue**: `play` event (for a logged-in player `name` is ignored and the join carries the token) → stage Queued, screen matchmaking with
  `timeControlLabel`, persist the guest name if changed. Socket open → `send join` (with token when logged in,
  name otherwise, `time_control`); socket not open → `reconnect` command and the join waits for `socketOpen`.
  `cancel` → `send leave_queue` (only if the join was sent), menu. `timeControl` event (menu chips) → persist,
  `view.timeControl`. The `socketOpen` state is told by events (`socketOpen` / `socketClosed`); the flow starts
  assuming closed and the adapter dispatches `socketOpen` on every open.
- **D13 Splash**: `matchStarted` (from ClientMatch) → cancel the rejoin timer, leave the queue state (today's
  `inQueue = false`) and the rejoin state (`droppedAt = null`), persist the rejoin token, stage Splash, screen
  splash with `You are <Side> vs <name> · <control label>`, `startTimer splash at now + 2000`, and the command
  `{ type: "matchInfo", name, control }` (`name` = the account's username or the guest name, for
  `ClientMatch.setName`; `control` = the label, for `hud.setTimeControl`). Timer
  fires or `duelEntered` arrives → stage In match, screen none, command `{ type: "startBoardView", side }` (once).
- **D14 Game over**: ClientMatch `gameOver` (in Splash, In match or Rejoining) → if stage Splash,
  `startBoardView` first (today's `endSplash`); cancel splash and rejoin timers, persist rejoin token null,
  `screen = null`, stage
  Game over, `view.gameOver = { text, record }`, command `{ type: "endMatch" }` (adapter: keep the final highlights,
  clear the toast — today's `gameOver` case).
- **D15 One reset path**: `playAgain` and `mainMenu` (game over buttons) both emit
  `{ type: "resetGame" }` first — the adapter runs today's full cleanup: `match.reset()`, `hud.hideOutcome()`,
  board input reset, `hud.reset()`, `scene.clearBoard()`, `leaveFirstPerson()`, highlights refresh — then Queued
  or Home. A failed rejoin also emits `resetGame` (fixes the missing HUD / board clear) before its game over.
  `resetGame` now includes `leaveFirstPerson()` for Play again / Main menu too (harmless when already out of it).
  The adapter runs a dispatch's commands in order and renders `view()` after them, so `hud.reset()` never wipes the
  game over screen it is about to show.
- **D16 Rejoin**: entering Rejoining sets `droppedAt = now`, `screen = "rejoining"`, cancels the splash timer and
  starts `startTimer rejoin at now + 1000`. A `timer splash` acts only in stage Splash; `timer rejoin` only in
  Rejoining. `duelEntered` in Rejoining is ignored (the server answers a rejoin with `match_started` first, D13). Two ways in:
  boot with a stored rejoin token (no Home fetches even when logged in), and `socketClosed { inDuel: true }` while
  In match or Splash (the adapter passes `match.socketClosed()`'s answer). `socketOpen` while Rejoining →
  `send rejoin {token}`. The timer is the only retry clock: `timer rejoin` at `now`:
  - `now - droppedAt >= 15 000` → failed (no reconnect);
  - else `reconnect` only if the socket is closed (an open socket is waiting for the rejoin answer and is left
    alone), and `startTimer rejoin at now + 1000`.
  `socketClosed` while Rejoining → nothing (the timer retries; this also fixes a boot rejoin whose socket closes,
  which today stays on "Rejoining…" forever). Failed (`rejoin_rejected` while Rejoining, or the window passed):
  cancel timers, persist rejoin token null, `resetGame`, `screen = null`, Game over with `rejoinFailedText()` and
  record 0–0.
  `matchStarted` while Rejoining → D13 (cancels the timer). Boot: the flow starts with the socket counted closed,
  so if the first socket is still connecting at boot+1000 the timer reconnects it (`Connection.reconnect` restarts
  the handshake) — accepted, harmless, as today's retries. Small change: today the last reconnect happens at 15 s
  and the next schedule fails; now the last reconnect is at ≤ 14 s and the 15 s tick fails.
- **D17 Connection lost in the chess phase** (intentional change, approved in the grilling; today the client
  shows nothing): the server removes a chess-phase seat whose socket died (the opponent wins, `opponent_left`), so
  the token is worthless and rejoining stays #15. `socketClosed { inDuel: false }` while Splash or In match → cancel
  timers, persist rejoin token null, `resetGame`, Game over with `Connection lost — match lost` and the match's
  record so far (`{ won, lost }` passed in the event by the adapter from ClientMatch's record — see Interfaces).
- **D17c A drop right after a rejoin**: the flow remembers `rejoined` (set by `matchStarted` while Rejoining,
  cleared by `gameOver` / reset). `socketClosed` in Splash with `rejoined` set is a duel drop whatever `inDuel`
  says (the duel state has not arrived yet; the server still holds the seat) → Rejoining again from `now`.
- **D17b When the adapter asks ClientMatch**: `match.socketClosed()` has side effects (it forgets the duel id and
  marks rejoining), so the adapter calls it only when `flow.view().stage` is `splash` or `inMatch`, and passes its
  answer as `inDuel`; in any other stage it dispatches `socketClosed { inDuel: false }` without calling it.
- **D18 Socket closed while Queued**: drop the queue state, menu with the note `Connection lost` (today's
  behaviour). Socket closed in Menu / Game over → nothing.
- **D18b Server messages out of stage**: `auth_failed` in any stage → the login-expired step (persist auth null);
  it changes the screen only in stage Menu or Queued (today it always shows the guest menu, but it only ever
  answers a `join`). `rejoin_rejected` outside Rejoining → ignored. `gameOver` / `duelEntered` outside Splash / In
  match / Rejoining → ignored. `matchStarted` while Queued → D13 (no timer to cancel). `matchStarted` in stage Menu → D13 too (code review: a Cancel racing the pairing loses; the server accepted the join, as the old code showed the splash for any match start).
- **D19b Events out of stage are ignored**: Menu-only events (`play`, `auth`, `logout`, `timeControl`, `openPage`)
  act only in stage Menu; `cancel` only in Queued; `playAgain` / `mainMenu` only in Game over. `authAnswered` is
  the exception (D9). An `authAnswered` ok while another login is already cached replaces it (the latest answer
  wins, as today) and, in stage Menu, goes to Home with fresh fetches.
- **D19 Screens and stages**: `view.screen` is the one screen showing: `"menu" | "profile" | "history" | "howto" |
  "settings" | "matchmaking" | "splash" | "rejoining" | null` (`null` = the game or the game over overlay).
  `openPage(page)` events (hub bar, menu buttons, See all, Back buttons → `"menu"`) change the screen only in
  stage Menu. `hub.ts` (`hubBar`, `coversGame`) stays and reads `view.screen`.
- **D20 Menu renders the view**: `view.menuEntry` is a counter bumped on the menu entries that today pass the stored
  name to `showMenu` — boot, cancel, login, logout, Main menu, expiry, connection lost; when it changes, Menu
  overwrites the name field with `view.prefill`. `openPage("menu")` (hub bar Home, How to play / Settings / History
  Back, See all's way back) does **not** bump it: the guest's typed name stays, as today's `showMenu()` without a
  prefill. `view.note` is set by the entry that has one and cleared by every other move to the menu screen
  (including `openPage("menu")`); Menu writes it whenever it renders. Every move to the menu screen with an account
  (bumping or not) emits Home's fetches (D10). Between entries Menu never touches the field. Settings: `render` calls
  `h.onSettingsOpen()` when the screen turns to `"settings"` and fills the form from it.
  Rest of D20: `Menu.render(view)` replaces `showMenu`, `showMatchmaking`, `showSplash`,
  `showRejoining`, `hideScreens`, `setAccount`, `selectTimeControl`, the Home / Profile / History trios. Menu keeps
  only DOM events → handler calls, and the settings form (`showSettings` values come from the adapter when
  `view.screen` becomes `"settings"`). Rendering is idempotent: unchanged parts are not rewritten (the name field is
  set only from `view.prefill` when it changes, so typing is never overwritten); the matchmaking timer keeps
  ticking from `view.queuedAt`.
- **D21 Delete the shallow helpers**: `net/answer.ts`, `net/answer.test.ts`, `net/rejoin.ts` are deleted; their test
  cases are rewritten against `ClientFlow` (replace, don't layer). `REJOIN_WINDOW_MS` and the retry step move into
  `clientFlow.ts`.
- **D22 Behaviour otherwise unchanged** (except the fixes and changes marked in D9, D15, D16, D17): same texts,
  same requests, same screens, same storage keys.
- **D23b Stored auth form**: `persist auth` carries `JSON.stringify(auth)` (the full `Auth`, token + summary) or
  `null`.
- **D23 Guest name and boot order**: the flow keeps the guest name itself (`play` sets it; `playAgain` reuses it; not
  re-persisted when unchanged). `main.ts` parses stored auth with `parseAuth` before the constructor and maps
  `persist auth` (a JSON string of the `Auth`, or null) back to storage. `main.ts` dispatches `boot` before it
  registers `conn.onOpen`, and dispatches `socketOpen` right after `boot` itself if `conn.open` is already true (the
  flow starts counting the socket closed).

## Interfaces

```ts
// client/src/game/clientFlow.ts
export type Stage = "menu" | "queued" | "splash" | "inMatch" | "rejoining" | "gameOver";
export type Screen = "menu" | "profile" | "history" | "howto" | "settings" | "matchmaking" | "splash" | "rejoining" | null;
export type Half<T> = { state: "loading" } | { state: "ok"; value: T } | { state: "error"; text: string };

export interface FlowView {
  stage: Stage;
  screen: Screen;
  account: AccountSummary | null;     // the cached summary
  prefill: string;                    // guest name for the field
  note: string;                       // under the menu buttons
  timeControl: string;                // selected chip id
  login: { busy: boolean; error: string };
  home: { stats: Half<Profile>; recent: Half<HistoryEntry[]> };
  profile: { profile: Half<Profile>; graph: Half<HistoryEntry[]> };  // Menu draws ratingPoints(entries)
  history: Half<HistoryEntry[]>;
  queuedAt: number | null;            // matchmaking timer start
  searching: string;                  // "Blitz 3 + 2"
  splash: string;                     // splash text
  gameOver: { text: string; record: { won: number; lost: number } } | null;
  menuEntry: number;                  // bumped on every menu entry (D20)
}

export type FlowEvent =
  | { type: "boot" }
  | { type: "play"; name: string } | { type: "cancel" } | { type: "timeControl"; id: string }
  | { type: "auth"; kind: "login" | "signup"; username: string; password: string }
  | { type: "authAnswered"; result: AuthResult } | { type: "logout" }
  | { type: "openPage"; page: "menu" | "profile" | "history" | "howto" | "settings" }
  | { type: "answered"; request: FetchRequest; result: HistoryResult | ProfileResult }
  | { type: "playAgain" } | { type: "mainMenu" }
  | { type: "socketOpen" } | { type: "socketClosed"; inDuel: boolean; record: { won: number; lost: number } }
  | { type: "authFailed" } | { type: "rejoinRejected" }
  | { type: "matchStarted"; side: Color; opponentName: string; rejoinToken: string; timeControl: string }
  | { type: "duelEntered" } | { type: "gameOver"; text: string; record: { won: number; lost: number } }
  | { type: "timer"; id: "splash" | "rejoin" };

export type Command =
  | { type: "send"; msg: ClientMessage } | { type: "reconnect" }
  | { type: "persist"; key: "name" | "timeControl" | "auth" | "rejoinToken"; value: string | null }
  | { type: "startTimer"; id: "splash" | "rejoin"; at: number } | { type: "cancelTimer"; id: "splash" | "rejoin" }
  | { type: "fetch"; request: FetchRequest }
  | { type: "authenticate"; kind: "login" | "signup"; username: string; password: string }
  | { type: "logoutRequest"; token: string }
  | { type: "matchInfo"; name: string; control: string } | { type: "startBoardView"; side: Color }
  | { type: "resetGame" } | { type: "endMatch" };

export class ClientFlow {
  constructor(stored: Stored, suggestName?: () => string);
  dispatch(event: FlowEvent, now: number): Command[];
  view(): FlowView;
}
```

- `AuthResult` = what `authenticate` resolves to today (`{ ok: true; auth } | { ok: false; error }`), exported from
  `net/auth.ts` if not already.
- `ClientMatch` gains a read-only `record` getter (`{ won, lost }`) for D17 (already kept privately).
- `Menu`: constructor handlers become `MenuHandlers = { dispatch(e: FlowEvent): void; onSettingsOpen(): Settings;
  onSettings(s: Settings): void }`; public `render(view: FlowView)`, `showing()` / `coversGame()` read the last
  rendered view, `tick(now)` as today.
- `Hud.showGameOver` unchanged; the adapter calls it when `view.gameOver` turns non-null and wires its buttons to
  `playAgain` / `mainMenu` events.

## Expected behaviours (tests, `clientFlow.test.ts`, node)

Helpers: `flow(stored)` with an injected `suggestName = () => "player-7"`, `run(f, ...events)` collecting
commands, a fake `now`; tests dispatch `socketOpen` explicitly when they need an open socket.

Boot and storage
- **F1** no stored values → stage menu, screen menu, guest, prefill `player-7`, timeControl `10+0`; `boot` emits no
  commands.
- **F2** stored invalid name `"a<b>"` → suggestion; stored `"4+0"` → `10+0`; stored valid values kept.
- **F3** stored auth → `boot` emits Home's two fetches (stats profile, recent history limit 5, same seq, the token);
  `home.stats` loading, `view.account` = cached summary.
- **F4** stored rejoin token (with stored auth too) → stage rejoining, screen rejoining, `startTimer rejoin`, no Home
  fetches; `socketOpen` → `send rejoin {token}`.

Queue
- **F5** guest `play("neo")` socket closed → `persist name "neo"`, `reconnect`, stage queued, screen matchmaking,
  `searching` `"Rapid 10 + 0"`, `queuedAt = now`; then `socketOpen` → `send join {name:"neo", time_control:"10+0"}`
  once (a second `socketOpen` sends nothing).
- **F6** logged in `play("")` socket open → `send join {name:"", token, time_control}`, no name persisted.
- **F7** `timeControl("3+2")` → `persist timeControl "3+2"`, view `3+2`; next join carries `"3+2"`.
- **F8** `cancel` after the join was sent → `send leave_queue`, screen menu; before it was sent → no send, and a
  later `socketOpen` sends no join.
- **F9** `socketClosed` while queued → menu, note `Connection lost`, no join on the next open.

Login
- **F10** `auth(login…)` → `authenticate` command, `login.busy`; `authAnswered` ok → `persist auth`, account in view,
  menu screen, Home fetches; error → `login.error` text, busy off, still guest.
- **F11** `logout` → `logoutRequest {token}`, `persist auth null`, guest menu.
- **F10c** `authAnswered` ok while the screen is How to play → Home with fetches. A `play` while queued, a `logout`
  in game over, `openPage` while in match → no commands.
- **F10b** `authAnswered` ok after the player moved to the queue → `persist auth`, account in view, screen stays
  matchmaking, no fetch; a second `auth` while busy → no command.
- **F12** `authFailed` while queued → `persist auth null`, stage menu, note `Login expired — play as guest`, no join
  later.

Hub pages and late answers (the old `answer.test.ts` cases, through the flow)
- **F13** `openPage("history")` → `fetch list` (no limit), `history` loading, screen history; answered ok → `ok` with
  the entries; error → `error` text.
- **F14** `openPage("profile")` → profile + graph (limit 50) fetches, one seq; graph answer → `profile.graph` ok with
  the entries (Menu turns them into points with `ui/graph.ts`'s `ratingPoints`; the flow imports nothing from `ui/`).
- **F14b** reopening History after an ok answer → `history` back to loading until the new answer.
- **F15** an answer from an older open of the same page (seq superseded) → ignored; for a page no longer showing →
  ignored; with another login's token → ignored (even a 401).
- **F16** a current 401 → `persist auth null`, guest menu with the expired note.
- **F17** a stale 401 (page left): while queued with join sent → `send leave_queue` + guest menu with note; queued
  with join waiting → no send, the later `socketOpen` sends no join, guest menu with note; on Settings → only
  `persist auth null`, screen stays settings; a History open's 401 arriving after the player went back to Home
  (Home's open has a newer seq of its own page; History is not showing) → guest menu with note.
- **F18** stats answer with changed rating → `persist auth` whose value parses to `{ token: <same>, account: { …,
  rating: <new> } }`; unchanged → no persist.
- **F18b** `menuEntry`: bumped by boot, cancel, logout, login, Main menu, expiry, connection lost; not bumped by
  `openPage("menu")` from How to play (prefill untouched there, note cleared, Home fetches when logged in).

Match
- **F19** `matchStarted` → `persist rejoinToken`, `matchInfo {name, control}`, screen splash with `You are White vs bob · Blitz 3 + 2`,
  `startTimer splash at now+2000`; `timer splash` → `startBoardView white`, screen null, stage inMatch; a second
  `timer splash` → nothing.
- **F20** `duelEntered` during the splash → `cancelTimer splash`, `startBoardView`, screen null.
- **F21c** a stale 401 during game over → `persist auth null`, `view.account` null, screen unchanged; then
  `playAgain` → `send join` as a guest with the stored name.
- **F21b** `gameOver` during the splash → `startBoardView` before the game over commands. `gameOver` in stage menu →
  no commands.
- **F21** `gameOver` → `cancelTimer splash` + `cancelTimer rejoin`, `persist rejoinToken null`, `endMatch`,
  stage gameOver, `view.gameOver` set.
- **F22** `playAgain` → `resetGame` then the queue steps (F5/F6); `mainMenu` → `resetGame`, menu (with Home fetches
  when logged in), `view.gameOver` null.

Rejoin
- **F23c** rejoined (`matchStarted` while rejoining) then `socketClosed {inDuel:false}` during the splash → rejoining
  again, not connection lost.
- **F23b** Splash then `socketClosed {inDuel:true}` → `cancelTimer splash`, rejoin timer; a later `timer splash` →
  no command. `duelEntered` while rejoining → no command.
- **F23** in match `socketClosed {inDuel:true}` at t → stage rejoining, screen rejoining,
  `startTimer rejoin at t+1000`; `timer rejoin` at t+1000 (socket closed) → `reconnect` + `startTimer rejoin at
  t+2000`; `socketOpen` → `send rejoin`; `timer rejoin` at t+2000 with the socket open → no reconnect, next timer
  only; `socketClosed` while rejoining → no command; timer at t+14 000 → reconnect; at t+15 000 → failed (F24).
- **F24** a `timer rejoin` at t+15 000 → failed: `cancelTimer`s, `persist rejoinToken null`, `resetGame`, game over
  with `rejoinFailedText()`, 0–0.
- **F25** `rejoinRejected` → the same failure.
- **F26** `matchStarted` while rejoining → splash again (F19), rejoin timer cancelled.
- **F27** boot rejoin whose socket closes → the boot timer retries (`reconnect` at boot+1000), fails at boot+15 000
  (not stuck).

Connection lost
- **F28** in match `socketClosed {inDuel:false, record:{won:1,lost:0}}` → `cancelTimer`s, `persist rejoinToken null`,
  `resetGame`, game over `Connection lost — match lost`, record 1–0. During the splash too.
- **F29** `socketClosed` in menu or game over → no commands.

Manual (browser, the user): **M1** guest and logged-in Home, Profile, History as before; **M2** queue / cancel /
time control; **M3** a full match to game over, Play again and Main menu each clean the board and HUD; **M4** kill
the server mid-duel → rejoining → restart within 15 s → back in the duel; past 15 s → rejoin failed screen with a
clean board; **M5** kill the server in the chess phase → `Connection lost — match lost` (new: today nothing shows; the server
removes the dead seat and the opponent wins `opponent_left`, as `gateway/mod.rs`'s
`when_one_client_disconnects_the_other_is_told_the_match_ended` shows); **M6** reload mid-duel
(boot rejoin); **M7** expire the token (delete the Redis key) then open History → guest menu with the note.

## Edge cases

- Double `socketOpen` (reconnect storms) never sends two joins or two rejoins per open request.
- A `timer` event for a cancelled id is ignored (the adapter may race a `clearTimeout`).
- `openPage` outside stage Menu is ignored (hub bar is hidden there anyway).
- `authAnswered` arriving after logout/login changes is applied as the latest login (as today).

## Affected files

- New: `client/src/game/clientFlow.ts`, `clientFlow.test.ts`.
- Changed: `client/src/main.ts` (adapter), `client/src/ui/menu.ts` (`render`), `client/src/game/clientMatch.ts`
  (`record` getter), `client/src/net/auth.ts` (export `AuthResult` if needed).
- Deleted: `client/src/net/answer.ts`, `answer.test.ts`, `client/src/net/rejoin.ts`.
- Docs: CLAUDE.md = AGENTS.md (client tests list: `client/src/game` already covers it; drop "late-answer guard" from
  the `client/src/net` note), `docs/architecture/README.md` client section if it names main.ts's role.

## Implementation order (vertical slices, each red → green)

Slices 1–7 build the pure module only (main.ts untouched, everything compiles). Every behaviour decision lives in
the flow and is covered by F1–F29; what remains for the adapter is mechanical (events in, commands out), and
Menu's only render-time rule (when to overwrite the name field) is a counter comparison whose bumps F18b tests.
Each intentional change
(D15 failed-rejoin reset, D16 boot-rejoin retries, D17 connection lost) lands in its own commit for bisecting.

1. Boot + storage (F1–F4): `ClientFlow` constructor, `view`, `boot`.
2. Queue (F5–F9).
3. Login (F10–F12) and the one expired path.
4. Hub pages + late answers (F13–F18); `answer.ts` cases move here.
5. `ClientMatch.record` getter (test in clientMatch.test.ts), then splash + game over + reset (F19–F22, F21b).
6. Rejoin (F23–F27).
7. Connection lost (F28–F29).
8. Wire the adapter in one slice (the old `show*` callers and flags cannot half-exist): `Menu.render(view)`
   replaces the `show*` methods; `main.ts` creates the flow, dispatches every event (menu, hub, login, queue,
   socket, `auth_failed`, `rejoin_rejected`, the ClientMatch effects, timers) and runs every command; delete
   `answer.ts`, `answer.test.ts`, `rejoin.ts` and the old flags (`inQueue`, `wantJoin`, `splashTimer`, `droppedAt`,
   `retryTimer`, seqs). Build; manual M1–M7 (M3 also covers D15's extra `leaveFirstPerson`).
9. Docs.
