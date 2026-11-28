# Plan: Private match by invite link

Issue: #64. Relies on [GLOSSARY.md](../../GLOSSARY.md) (**Private match**, **Invite**, **Invite code**, **Queue**, **Ready card**, **Time control**, **Rematch**, **Guest**, **Account**, **Session**, **Rejoin**) and ADR-0002 (the protocol mirrors change together), ADR-0006 (rejoin tokens are per match). No new ADR: invites are in-memory routing data in the matchmaker, as cheap to change as the queues.

## Goal

A player creates a **Private match** from the **Ready card** with a **Time control**. The server returns an **Invite code**, and the card shows it with the link `/?join=<code>`. A friend who opens the link (guest or account) and clicks Join match is paired with the host at once, with no queue and random colours. The match is then like any other: rated and recorded when accounts play, with a **Rematch** after it.

## Out of scope (follow-up issues filed)

- Typing an invite code by hand: #81.
- Marking private matches in **Match history**: #82.
- Invites across server processes: #83.
- Previewing an invite (host, time control) before joining: #84, since built (`docs/plans/invite-preview.md`).

## Decisions

| # | Decision |
|---|---|
| D1 (Q1) | **Rated and recorded like a queued match**: `Match::new(..).timed(tc).recording_to(db)`, same path. Guests unrated. |
| D2 (Q2) | **No playing yourself.** An invite used by the host's own account (from another socket) is refused with reason `own_invite`; the invite stays open. Two guests are never "the same" (a guest has no account), as in the queue (accounts D3). |
| D3 (Q3) | **Invite code**: 8 characters drawn uniformly from the 31-character alphabet `ABCDEFGHJKMNPQRSTUVWXYZ23456789` (no 0, O, 1, I, L), with `rand`. Regenerated if it collides with an open invite. Matched case-insensitively: the server uppercases the code it is given, and surrounding whitespace is trimmed. The link is `<origin>/?join=<code>`. |
| D4 (Q4) | **The host waits on the Ready card.** "Waiting for your friend", the time control label, the code, the link, **Copy link** and **Cancel**. `INVITE_TTL` = 10 min from creation. At expiry the server removes the invite and sends `invite_expired`; the host's session returns to Idle and the client returns to the menu with the note `Invite expired`. Cancel (`leave_queue`) or the host's socket closing removes the invite at once. |
| D5 (Q5) | **The friend clicks to join.** On boot the client reads `join` from the URL query, removes it from the address bar (`history.replaceState`, other params kept), and the Ready card opens in join mode: "Join private match", the name field for guests (validated as for Play; accounts see their username as for Play), **Join match** and **Dismiss**, nothing else: Enter arena, Create private match and the time-control chips are hidden (the invite's control is used), so `play` and `createInvite` cannot run with an invite pending. While the join is in flight the card shows the search panel with "Joining…" and no Cancel. No preview here (since #84 the card shows an **Invite preview**, `docs/plans/invite-preview.md`): the splash shows opponent and time control once matched. Dismiss returns the card to normal and forgets the code. |
| D6 (Q6) | **One failure message.** An unknown, expired, used or cancelled code, and a code whose host's socket is gone, all get reason `unavailable`. The client shows `This invite has expired or was already used` as the Ready card note, back in normal mode (code forgotten). `own_invite` shows `You can't join your own invite`, also back in normal mode. |
| D7 (Q7) | **One thing at a time.** A host's session is in the gateway's Queued state: it cannot queue, create another invite (a second `create_invite` gets the "already joined" error, so a session never holds two invites) or join one ("already joined" error, as for a second `join`). The client offers Create private match and the join mode only from the menu stage. |
| D8 (Q8) | **Colours by the matchmaker's coin**, as for the queue (`true` = the host plays white). |
| D9 | **Protocol** (shared `protocol.rs` ↔ `client/src/net/protocol.ts`, ADR-0002). Client → server, first messages on a socket like `join`: `{"type":"create_invite","name":…,"token"?:…,"time_control":…}` (fields and defaults as `join`); `{"type":"join_invite","name":…,"token"?:…,"code":…}`. Server → client: `{"type":"invite_created","code":"ABCD2345"}` (after `welcome`); `{"type":"invite_rejected","reason":"unavailable"|"own_invite"}` (instead of `welcome`); `{"type":"invite_expired"}`. Cancelling reuses `leave_queue`. The `Welcome` doc comment becomes "Reply to `join`, `create_invite` or a successful `join_invite`", and the new client variants are documented as first messages on a socket, like `join`. A successful `join_invite` gets `welcome`, then the match's usual `assigned`-driven `match_started` and `match_state`. |
| D10 | **Matchmaker API.** `create_invite(session_id, who, tc, tx) -> String` (the code); `join_invite(session_id, who, code, tx) -> Result<(), InviteRefused>` with `InviteRefused::{Unavailable, OwnInvite}`, which under the lock checks the host's `Seat.tx.is_closed()` (closed → remove the invite, `Unavailable`), refuses the host's own account, and on success removes the invite and starts the match through the same private helper `join` uses after pairing (`start_pair(first, second, tc)`: coin, `Match::new(..).timed(tc).recording_to(db).spawn()`, rejoin registration), `first` being the host; both `Seat`s get fresh `rejoin_token`s as `join` gives them; `leave(session_id)` also removes that session's invite, found by scanning the invites for the host's `session_id` (returns `true` if it removed a queued seat or an invite). `create_invite`, `join_invite`, `leave` and the expiry task all use the invites mutex; `join_invite` takes the invite out under the lock and starts the match after releasing it, as `join` does. The TTL is a `Matchmaker` field (`INVITE_TTL` by default); `#[cfg(test)] with_invite_ttl(Duration)`, which sets it, is added in commit (c) with G8, its first caller. The match spawning after the lock is released is harmless: a host `leave` in between finds nothing (the invite is gone) and the host's `Assigned` follows, as for the queue. No rate limit on joins: 31⁸ ≈ 8.5·10¹¹ codes, single use, 10 min, make guessing pointless (unlike passwords, ADR-0013). The invites live behind an `Arc<Mutex<HashMap<code, Invite>>>` so the expiry task (one `tokio::spawn` per invite, sleeping the TTL) can remove it; the task removes only the invite it was spawned for (an invite id, not just the code), then `send().await`s `SessionEvent::ToClient(InviteExpired)` to the host (outside the lock; an error means the host's session is gone, ignored). The gateway handles it in `forward`, which sets Idle only in the Queued state. `Invite` keeps the task's `JoinHandle`, and every removal other than the task's own (use, cancel, host gone) aborts it. `join_invite` checks in this order under the lock: unknown code → `Unavailable`; host's `tx` closed → remove, `Unavailable`; same account as the host → `OwnInvite` (so a gone host is `Unavailable` even for the same account); else take the invite. The `queues` and `invites` mutexes are never held at the same time (`leave` takes them one after the other), so they cannot deadlock. |
| D11 | **Gateway.** `ClientMessage::CreateInvite` and `JoinInvite` join `Join` and `Rejoin` in every place `session.rs` names them: `begin` (handles all four), the Idle arm, the GameOver arm (Play again: leave rematch, then `pending`), the `LeavingGameOver` arm (`pending` holds any of the four), the "already joined" arm (G5), and `to_command` (`=> None`). `create_invite` from Idle: identify (bad token → `auth_failed`, as `join`), send `welcome`, then `invite_created`, state Queued. `join_invite` from Idle: identify, call `join_invite` with a fresh event channel; `Ok` → send `welcome`, state Queued (the match's `Assigned` follows); `Err` → send `invite_rejected`, stay Idle. On `Ok` the match is already spawned when `welcome` is sent; the state is set to Queued (holding the receiver) before that send, so if it fails the session closes, the receiver drops and the match sees the seat's channel closed, as for any player who vanishes at the start: accepted. Both from GameOver behave like Play again's `join` (leave rematch first, rematch D8). In the Queued state `forward` sends `invite_expired` to the client, then sets the state to Idle, dropping the receiver (no `Assigned` can follow: the invite is gone). A `leave_queue` that arrives after the invite was used finds nothing (`leave` → `false`), so the host stays Queued and its `Assigned` follows, as for the queue today. A socket closing in Queued calls `leave` (already), which removes the invite. |
| D12 | **Client flow.** New events: `inviteLink {code}` (boot, from the URL), `createInvite`, `joinInvite {name}`, `dismissInvite`, `inviteCreated {code}`, `inviteRejected {reason}`, `inviteExpired`, `copyLink`. New view field `invite: { mode: "join"; code } | { mode: "host"; code: string \| null } | null` (`code` null while waiting for `invite_created`). Hosting and joining use the `queued` stage and the `matchmaking` screen, like Play; the pending first message (join / create_invite / join_invite) is sent when the socket opens, as join is today (`docs/plans/client-flow.md` D12). Cancel works while hosting: it sends `leave_queue` only if the create was sent (the existing `joinSent`); otherwise it drops the pending `create_invite`. While joining (`join_invite` sent, no answer yet) there is no Cancel. `createInvite` and `joinInvite` act only in the `menu` stage (like `play`), and both validate the name only for guests, as `play` does (an invalid guest name sends nothing), and the Ready card hides the name field for accounts in join mode as it does for Play. `copyLink {origin}` carries the page origin, so the flow needs no constructor change; it emits `{type:"copy", text: inviteLink(origin, code)}`, which `main.ts` handles in its command switch with `navigator.clipboard.writeText` (a failure is ignored). `welcome` is already ignored by the flow (main.ts), also while joining. `inviteRejected`, `inviteCreated` and `inviteExpired` outside the `queued` stage are ignored. **Who clears `invite`:** `dismissInvite`, `inviteRejected`, `inviteExpired`, `matchStarted`, `cancel`, a socket close while hosting or joining, and `authFailed` while hosting. `enterMenu` does not clear it, so join mode survives login, logout and `authFailed` while joining. `authFailed` (an expired token) while hosting → the usual expired path (token dropped, menu, expired note), `invite` null; while joining → the same, but `invite` goes back to `{mode:"join", code}` so the player can join as a guest. Login expiring while hosting (`expired(true)`) sends `leave_queue` as today and clears `invite`. |
| D13 | **A saved rejoin token goes first.** If boot goes to rejoining, the `join` code is kept (and stripped from the URL): after a `rejoin_rejected` (whose game over text shows first, as today) Main menu opens join mode with it; a successful rejoin drops it at `matchStarted`, for good (intended: the player is back in their match). |
| D14 | **Login state.** In join mode a logged-in player joins as their account (token), a guest under the name field; logging in or out while the card is in join mode keeps join mode. |

## Expected behaviours (tests)

Shared protocol (`shared/src/protocol.rs` tests) ↔ client (`client/src/net/protocol.test.ts` or the existing shape test file):

- **W1** The five messages serialise to exactly the D9 JSON. `create_invite` without `token`/`time_control` deserialises with `None`/`10+0`. `invite_rejected` reasons are `unavailable` and `own_invite`. The same literals are asserted on the TS side.

Matchmaker (`services/matchmaking.rs`, coin fixed):

- **M1** `create_invite("h", alice, 3+2)` returns an 8-character code from the D3 alphabet. `join_invite("f", bob, code)` → `Ok`, and both receivers get `Assigned` then `MatchStarted` with time control 3+2. With coin `true`, alice is white.
- **M2** The code is case-insensitive and trimmed: the test takes the code `create_invite` returned, lowercases it and pads it with spaces; `join_invite` with that works.
- **M3** Single use: a second `join_invite` with the same code → `Err(Unavailable)`.
- **M4** Unknown code → `Err(Unavailable)`.
- **M5a** Own invite: account `neo` hosts; `join_invite` by `neo` on another session → `Err(OwnInvite)`; the invite is still open (then `trinity` joins → `Ok`).
- **M5b** A gone host is checked first: `neo` hosts, its receiver is dropped; `neo` joining → `Err(Unavailable)`.
- **M6** Cancel: `leave("h")` → `true`; then `join_invite` → `Err(Unavailable)`.
- **M7** Host gone: the host's receiver is dropped; `join_invite` → `Err(Unavailable)`, and the invite is removed.
- **M8** Invites are not in the queue: a `join` for 3+2 while an invite for 3+2 is open does not pair with the host.
- **M9** Expiry (paused tokio time, the default 10 min TTL): after `INVITE_TTL` the host's receiver gets `ToClient(InviteExpired)`; `join_invite` → `Err(Unavailable)`. Before `INVITE_TTL` a join still works.
- **M10** An expiry task never removes a newer invite: host creates, cancels, creates again (new code); the first task firing at its TTL leaves the second invite open.
- **M11** A `leave` after the invite was used returns `false` (the host is already paired).

Gateway (`gateway/mod.rs`, real sockets):

- **G1** `create_invite` → `welcome`, then `invite_created {code}`; a second socket's `join_invite {code}` → `welcome`, then both get `match_started` (time control as created, opposite sides).
- **G2** `join_invite` with an unknown code → `invite_rejected {reason:"unavailable"}` and no `welcome`; the same socket can then `join` the queue normally.
- **G3** The host sends `leave_queue` → the friend's `join_invite` → `invite_rejected`.
- **G4** The host's socket closes → the friend's `join_invite` → `invite_rejected`.
- **G5** A hosting socket sending `join` or `join_invite` → `error {"already joined"}`.
- **G6** `create_invite` with a bad token → `auth_failed`, no invite created.
- **G7** After a finished match (game over screen), `create_invite` works like Play again (rematch closes for the opponent), and so does `join_invite` (on the other finished player's socket), after the opponent left the game over screen (its `leave_rematch` closes the pairing first).
- **G8** A host whose invite expired (real sockets, so no paused time: the gateway test helper builds `AppState` with `Matchmaker::with_invite_ttl(200 ms)`) gets `invite_expired`, then can `create_invite` again on the same socket.

Client flow (`clientFlow.test.ts`):

- **F1** `createInvite` from the menu → stage `queued`, screen `matchmaking`, `invite = {mode:"host", code:null}`; with the socket open it sends `create_invite` (guest: name + time control; account: token).
- **F2** `inviteCreated {code}` → `invite.code` set. `copyLink {origin}` → command `copy` with `<origin>/?join=<code>`.
- **F3** `cancel` while hosting → sends `leave_queue`, back to menu, `invite` null.
- **F4** `inviteExpired` → menu, note `Invite expired`, `invite` null.
- **F5** `inviteLink {code}` at boot (no rejoin token) → menu with `invite = {mode:"join", code}`. `joinInvite {name}` → sends `join_invite` with the code (guest name validated; invalid name → nothing). `dismissInvite` → `invite` null.
- **F6** `inviteRejected {unavailable}` → menu, note `This invite has expired or was already used`, `invite` null; `{own_invite}` → note `You can't join your own invite`.
- **F7** `matchStarted` after hosting or joining → as after the queue (splash, then match), `invite` null.
- **F8** A rejoin token at boot plus `inviteLink` → rejoining; `rejoinRejected` → game over text, then `mainMenu` → menu with `invite = {mode:"join", code}`; on the other path `matchStarted` → `invite` null (D13).
- **F9** Socket closes while hosting → menu, `Connection lost`, `invite` null (as queued).
- **F10** Login or logout in join mode keeps `invite.mode === "join"` (D14).
- **F11** `authFailed` while hosting → menu, expired note, `invite` null; while joining → menu, expired note, `invite = {mode:"join", code}`, and a following `joinInvite` sends a guest `join_invite`.
- **F12** `joinInvite` and `createInvite` outside the `menu` stage do nothing, nor with an invalid guest name; `cancel` before the socket opened sends nothing and drops the pending create.

URL helper (`client/src/game/inviteLink.ts`, pure):

- **U1** `readInvite(search)` takes `location.search` and returns `{code, rest}`: `code` is the trimmed, uppercased `join` value when it is 8 characters of the D3 alphabet, else `null`; `rest` is the search without `join` (`""` when nothing is left, no bare `?`), stripped whether or not the code was valid. `"?join=abcd2345&x=1"` → `{code:"ABCD2345", rest:"?x=1"}`; `"?join=ABCD2345"` → rest `""`; `"?x=1"`, `"?join="`, `"?join=abc"`, `"?join=ABCD234O"` → `code: null`. `inviteLink(origin, code)` → `${origin}/?join=${code}`.

Manual (browser, two windows): create, copy link, open in the other window as a guest and as an account, match starts with the chosen time control; Cancel; let one expire (or shorten TTL locally); own-account refusal; the URL loses `?join=` after load.

## Edge cases and errors

- The friend's `join_invite` arrives when the host's event channel is full: pairing happens in the match task, which reserves capacity for start messages (rematch D11), so nothing extra.
- Two friends race for one code: the matchmaker's mutex serialises them; one gets `Ok`, the other `Unavailable`.
- Expiry racing a join: whichever takes the lock first wins; the loser sees the invite gone (task: no-op; join: `Unavailable`).
- A host that already left (socket closed) before the expiry task fires: the task finds nothing (`leave` removed it) and sends nothing.
- `invite_expired` reaching a session that is no longer Queued (e.g. already paired): cannot happen, the invite was removed at pairing; if it did, it is forwarded and ignored by the client outside hosting.

## Affected files and interfaces

- `shared/src/protocol.rs`, `client/src/net/protocol.ts`: D9 messages (+ tests).
- `server/src/services/matchmaking.rs`: invites, `create_invite`, `join_invite`, `InviteRefused`, `INVITE_TTL`, `leave` (D10).
- `server/src/gateway/session.rs`: D11 (every `Join | Rejoin` site). `Matchmaker` gains `with_invite_ttl(Duration)` (tests only, `#[cfg(test)]`) so G8 can use a short TTL over real sockets.
- `client/src/game/clientFlow.ts`: D12–D14. `client/src/game/inviteLink.ts` (new, U1).
- `client/src/ui/menu.ts`, `client/index.html`: Ready card host and join modes, Create private match button.
- `client/src/main.ts`: read and strip the URL on boot, dispatch the new server messages, the `copy` command.
- Docs: `docs/game-design.md` (Private match section), `docs/architecture/README.md` (matchmaking + gateway rows), `CLAUDE.md` = `AGENTS.md` (current-code sentence).

## Slices

1. **Server and protocol: invites end to end** (one slice: `server` is a bin crate whose `to_command` and session matches are exhaustive over `ClientMessage`, and the gateway is the matchmaker's only caller, so neither the messages nor the matchmaker items can land alone under `clippy -D warnings`). Commit (a) holds all of the production code: the D9 messages in `protocol.rs` and `protocol.ts` (W1), the whole matchmaker part of D10 (every `InviteRefused` variant and check, the TTL field and expiry task, `leave`), and every D11 gateway arm, with tests W1, M1, M2, G1. Later commits only add tests, each run red against a deliberately broken copy (mutation) when the code already passes: (b) M3–M8, M11, G2–G6; (c) M9, M10, G8; (d) G7.
2. **Client: URL helper and host flow**: U1, F1–F4, F7, F9, F12; `main.ts` handles the `copy` command and dispatches `invite_created` and `invite_expired` to the flow (its `switch`es have no exhaustiveness check, so nothing else is needed for the build); `npm test`, `npm run build`.
3. **Client: join flow**: F5, F6, F8, F10, F11; `main.ts` dispatches `invite_rejected`.
4. **Client UI**: Ready card modes, Create private match, Copy link, URL read/strip in `main.ts`; `npm run build`; manual checks.
5. **Docs**.
