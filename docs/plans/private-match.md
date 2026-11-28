# Plan: Private match by invite link

Issue: #64. Relies on [GLOSSARY.md](../../GLOSSARY.md) (**Private match**, **Invite**, **Invite code**, **Queue**, **Ready card**, **Time control**, **Rematch**, **Guest**, **Account**, **Session**) and ADR-0002 (the protocol mirrors change together), ADR-0006 (rejoin tokens are per match). No new ADR: invites are in-memory routing data in the matchmaker, as cheap to change as the queues.

## Goal

A player creates a **Private match** from the **Ready card** with a **Time control**. The server returns an **Invite code**, and the card shows it with the link `/?join=<code>`. A friend who opens the link (guest or account) and clicks Join match is paired with the host at once, with no queue and random colours. The match is then like any other: rated and recorded when accounts play, with a **Rematch** after it.

## Out of scope (follow-up issues filed)

- Typing an invite code by hand: #81.
- Marking private matches in **Match history**: #82.
- Invites across server processes: #83.
- Previewing an invite (host, time control) before joining: #84.

## Decisions

| # | Decision |
|---|---|
| D1 (Q1) | **Rated and recorded like a queued match**: `Match::new(..).timed(tc).recording_to(db)`, same path. Guests unrated. |
| D2 (Q2) | **No playing yourself.** An invite used by the host's own account (from another socket) is refused with reason `own_invite`; the invite stays open. Two guests are never "the same" (a guest has no account), as in the queue (accounts D3). |
| D3 (Q3) | **Invite code**: 8 characters drawn uniformly from the 31-character alphabet `ABCDEFGHJKMNPQRSTUVWXYZ23456789` (no 0, O, 1, I, L), with `rand`. Regenerated if it collides with an open invite. Matched case-insensitively: the server uppercases the code it is given, and surrounding whitespace is trimmed. The link is `<origin>/?join=<code>`. |
| D4 (Q4) | **The host waits on the Ready card.** "Waiting for your friend", the time control label, the code, the link, **Copy link** and **Cancel**. `INVITE_TTL` = 10 min from creation. At expiry the server removes the invite and sends `invite_expired`; the host's session returns to Idle and the client returns to the menu with the note `Invite expired`. Cancel (`leave_queue`) or the host's socket closing removes the invite at once. |
| D5 (Q5) | **The friend clicks to join.** On boot the client reads `join` from the URL query, removes it from the address bar (`history.replaceState`, other params kept), and the Ready card opens in join mode: "Join private match", the usual name field for guests (validated as for Play), **Join match** and **Dismiss**. The time-control chips are hidden in join mode (the invite's control is used). No preview: the splash shows opponent and time control once matched. Dismiss returns the card to normal and forgets the code. |
| D6 (Q6) | **One failure message.** An unknown, expired, used or cancelled code, and a code whose host's socket is gone, all get reason `unavailable`. The client shows `This invite has expired or was already used` as the Ready card note, back in normal mode (code forgotten). `own_invite` shows `You can't join your own invite`, also back in normal mode. |
| D7 (Q7) | **One thing at a time.** A host's session is in the queued state: it cannot queue, create another invite or join one ("already joined" error, as for a second `join`). The client offers Create private match and the join mode only from the menu stage. |
| D8 (Q8) | **Colours by the matchmaker's coin**, as for the queue (`true` = the host plays white). |
| D9 | **Protocol** (shared `protocol.rs` ↔ `client/src/net/protocol.ts`, ADR-0002). Client → server, first messages on a socket like `join`: `{"type":"create_invite","name":…,"token"?:…,"time_control":…}` (fields and defaults as `join`); `{"type":"join_invite","name":…,"token"?:…,"code":…}`. Server → client: `{"type":"invite_created","code":"ABCD2345"}` (after `welcome`); `{"type":"invite_rejected","reason":"unavailable"|"own_invite"}` (instead of `welcome`); `{"type":"invite_expired"}`. Cancelling reuses `leave_queue`. A successful `join_invite` gets `welcome`, then the match's usual `assigned`-driven `match_started` and `match_state`. |
| D10 | **Matchmaker API.** `create_invite(session_id, who, tc, tx) -> String` (the code); `join_invite(session_id, who, code, tx) -> Result<(), InviteRefused>` with `InviteRefused::{Unavailable, OwnInvite}`, which on success removes the invite and spawns the match exactly as `join` does (rejoin tokens registered); `leave(session_id)` also removes that session's invite (returns `true` if it removed a queued seat or an invite). The invites live behind an `Arc<Mutex<HashMap<code, Invite>>>` so the expiry task (one `tokio::spawn` per invite, sleeping `INVITE_TTL`) can remove it; the task removes only the invite it was spawned for (an invite id, not just the code), then `try_send`s `SessionEvent::ToClient(InviteExpired)` to the host. |
| D11 | **Gateway.** `create_invite` from Idle: identify (bad token → `auth_failed`, as `join`), send `welcome`, then `invite_created`, state Queued. `join_invite` from Idle: identify, call `join_invite` with a fresh event channel; `Ok` → send `welcome`, state Queued (the match's `Assigned` follows); `Err` → send `invite_rejected`, stay Idle. Both from GameOver behave like Play again's `join` (leave rematch first, rematch D8). In the Queued state a forwarded `invite_expired` returns the session to Idle. A socket closing in Queued calls `leave` (already), which removes the invite. |
| D12 | **Client flow.** New events: `inviteLink {code}` (boot, from the URL), `createInvite`, `joinInvite {name}`, `dismissInvite`, `inviteCreated {code}`, `inviteRejected {reason}`, `inviteExpired`, `copyLink`. New view field `invite: { mode: "join"; code } | { mode: "host"; code: string \| null } | null` (`code` null while waiting for `invite_created`). Hosting and joining use the `queued` stage and the `matchmaking` screen, like Play; the pending first message (join / create_invite / join_invite) is sent when the socket opens, as join is today (D12 of client-flow). Cancel works while hosting (sends `leave_queue` once the create was sent). While joining (`join_invite` sent, no answer yet) there is no Cancel. New command `{type:"copy", text}` (main.ts writes it with `navigator.clipboard.writeText`; a failure is ignored). |
| D13 | **A saved rejoin token wins over an invite link.** If boot goes to rejoining, the `join` code is discarded (and still stripped from the URL). |
| D14 | **Login state.** In join mode a logged-in player joins as their account (token), a guest under the name field; logging in or out while the card is in join mode keeps join mode. |

## Expected behaviours (tests)

Shared protocol (`shared/src/protocol.rs` tests) ↔ client (`client/src/net/protocol.test.ts` or the existing shape test file):

- **W1** The five messages serialise to exactly the D9 JSON. `create_invite` without `token`/`time_control` deserialises with `None`/`10+0`. `invite_rejected` reasons are `unavailable` and `own_invite`. The same literals are asserted on the TS side.

Matchmaker (`services/matchmaking.rs`, coin fixed):

- **M1** `create_invite("h", alice, 3+2)` returns an 8-character code from the D3 alphabet. `join_invite("f", bob, code)` → `Ok`, and both receivers get `Assigned` then `MatchStarted` with time control 3+2. With coin `true`, alice is white.
- **M2** The code is case-insensitive and trimmed: `join_invite(.., " abcd2345 ".to_lowercase())` for code `ABCD2345` works. (The code is fixed with a test hook, or a test reads the created code and lowercases it.)
- **M3** Single use: a second `join_invite` with the same code → `Err(Unavailable)`.
- **M4** Unknown code → `Err(Unavailable)`.
- **M5** Own invite: account `neo` hosts; `join_invite` by `neo` on another session → `Err(OwnInvite)`; the invite is still open (then `trinity` joins → `Ok`).
- **M6** Cancel: `leave("h")` → `true`; then `join_invite` → `Err(Unavailable)`.
- **M7** Host gone: the host's receiver is dropped; `join_invite` → `Err(Unavailable)`, and the invite is removed.
- **M8** Invites are not in the queue: a `join` for 3+2 while an invite for 3+2 is open does not pair with the host.
- **M9** Expiry (paused tokio time): after `INVITE_TTL` the host's receiver gets `ToClient(InviteExpired)`; `join_invite` → `Err(Unavailable)`. Before `INVITE_TTL` a join still works.
- **M10** An expiry task never removes a newer invite: host creates, cancels, creates again (new code); the first task firing at its TTL leaves the second invite open.

Gateway (`gateway/mod.rs`, real sockets):

- **G1** `create_invite` → `welcome`, then `invite_created {code}`; a second socket's `join_invite {code}` → `welcome`, then both get `match_started` (time control as created, opposite sides).
- **G2** `join_invite` with an unknown code → `invite_rejected {reason:"unavailable"}` and no `welcome`; the same socket can then `join` the queue normally.
- **G3** The host sends `leave_queue` → the friend's `join_invite` → `invite_rejected`.
- **G4** The host's socket closes → the friend's `join_invite` → `invite_rejected`.
- **G5** A hosting socket sending `join` or `join_invite` → `error {"already joined"}`.
- **G6** `create_invite` with a bad token → `auth_failed`, no invite created.
- **G7** After a finished match (game over screen), `create_invite` works like Play again (rematch closes for the opponent).

Client flow (`clientFlow.test.ts`):

- **F1** `createInvite` from the menu → stage `queued`, screen `matchmaking`, `invite = {mode:"host", code:null}`; with the socket open it sends `create_invite` (guest: name + time control; account: token).
- **F2** `inviteCreated {code}` → `invite.code` set. `copyLink` → command `copy` with `<origin>/?join=<code>` (origin passed in at construction or with the event).
- **F3** `cancel` while hosting → sends `leave_queue`, back to menu, `invite` null.
- **F4** `inviteExpired` → menu, note `Invite expired`, `invite` null.
- **F5** `inviteLink {code}` at boot (no rejoin token) → menu with `invite = {mode:"join", code}`. `joinInvite {name}` → sends `join_invite` with the code (guest name validated; invalid name → nothing). `dismissInvite` → `invite` null.
- **F6** `inviteRejected {unavailable}` → menu, note `This invite has expired or was already used`, `invite` null; `{own_invite}` → note `You can't join your own invite`.
- **F7** `matchStarted` after hosting or joining → as after the queue (splash, then match), `invite` null.
- **F8** A rejoin token at boot plus `inviteLink` → rejoining; the code is dropped (D13).
- **F9** Socket closes while hosting → menu, `Connection lost`, `invite` null (as queued).
- **F10** Login or logout in join mode keeps `invite.mode === "join"` (D14).

URL helper (`client/src/game/inviteLink.ts`, pure):

- **U1** `readInvite("?join=abcd2345&x=1")` → `{code:"ABCD2345", rest:"?x=1"}`; `readInvite("?x=1")` → `null`; empty `join=` → `null`. `inviteLink(origin, code)` → `${origin}/?join=${code}`.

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
- `server/src/gateway/session.rs`: D11.
- `client/src/game/clientFlow.ts`: D12–D14. `client/src/game/inviteLink.ts` (new, U1).
- `client/src/ui/menu.ts`, `client/index.html`: Ready card host and join modes, Create private match button.
- `client/src/main.ts`: read and strip the URL on boot, dispatch the new server messages, the `copy` command.
- Docs: `docs/game-design.md` (Private match section), `docs/architecture/README.md` (matchmaking + gateway rows), `CLAUDE.md` = `AGENTS.md` (current-code sentence).

## Slices

1. **Protocol**: W1.
2. **Matchmaker invites**: M1–M8 (create, join, single use, own, cancel, host gone, not queued).
3. **Expiry**: M9, M10.
4. **Gateway**: G1–G7.
5. **Client flow + URL helper**: F1–F10, U1.
6. **Client UI**: Ready card modes, Create private match, copy, URL read/strip in `main.ts`; `npm run build`; manual checks.
7. **Docs**.
