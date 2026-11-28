# Plan: Preview a private match invite before joining

Issue: #84. Relies on [GLOSSARY.md](../../GLOSSARY.md) (**Invite**, **Invite code**, **Invite preview**, **Private match**, **Ready card**, **Display name**, **Time control**) and [docs/plans/private-match.md](private-match.md) (D3 codes, D5 join mode, D6 one failure message, D13 rejoin first). No ADR: a read-only REST lookup, as reversible as the other REST routes (ADR-0002's mirroring applies to the JSON, by hand, like the other REST bodies).

## Goal

A friend who opens an invite link sees who invited them and the time control before clicking Join match: "**neo** invited you · Blitz 3 + 2". An invite that is already gone is reported at once, without a join attempt.

## Out of scope

- An expiry countdown in the preview.
- Telling the host's own account "this is your own invite" in the preview (the join still refuses it, private-match D6).
- Polling or refreshing the preview.
- An attempt limit on lookups (Q3, see D3).

## Decisions

| # | Decision |
|---|---|
| D1 (Q1) | **`GET /api/invites/{code}`**, public (no token), returns `200 {"host": "<display name>", "time_control": "3+2"}` while the invite is open: the host seat's display name (an account's username, a guest's cleaned name) and the invite's time control id. The code is trimmed and uppercased, as `join_invite` does. Path syntax `/api/invites/{code}` (axum 0.8, as `history.rs`). Every answer carries `Cache-Control: no-store` (an invite's state changes within minutes). |
| D2 (Q2) | **One not-found answer.** Unknown, expired, used or cancelled codes, and an invite whose host's event channel is closed, all answer `404 {"error":"invite not found"}`. The lookup only reads: it never removes an invite (a gone host's invite is still removed by `join_invite` or the host's `leave`). |
| D3 (Q3) | **No attempt limit.** 31⁸ ≈ 8.5·10¹¹ codes, each open at most 10 min and once, make guessing pointless. A hit costs one sessionless request and reveals a display name: public for an account (the Leaderboard), not for a guest, but finding one open invite by guessing is out of reach. Same reasoning as `join_invite` (private-match D10, ADR-0013's limits are for passwords). |
| D4 (Q4) | **Fetched once, when join mode opens.** The flow's `inviteLink` event (private-match D12) also emits a new command `{type:"previewInvite", code}`, only when it set the invite (stages `menu` and `rejoining`); `main.ts` handles the command in its `run` switch: `void previewInvite(code).then((result) => dispatch({type:"invitePreviewed", code, result}))`. No polling. While it loads, the card shows "Join private match" and Join match works. |
| D5 (Q4) | **What the card shows.** `invite` (join mode) gains `preview: InvitePreview`: `{state:"loading"}`, `{state:"ok", host, timeControl}` or `{state:"none"}`. `ok` shows "**{host}** invited you" and the time-control label (`timeControlLabel`, e.g. "Blitz 3 + 2") under the Join private match title; the host name is set with `textContent`. `loading` and `none` show only "Join private match". |
| D6 (Q5) | **A 404 ends join mode.** `invitePreviewed` with `{ok:false, gone:true}` for the current code: in the `menu` stage → `invite` null and the note `This invite has expired or was already used` (the private-match D6 text); in `rejoining` or `gameOver` (rejoin first, private-match D13) → `invite` null, no note; in `queued` (the join is already in flight) → ignored, the join's answer decides. A network error, 5xx or malformed body → `{ok:false, gone:false}` → `preview = {state:"none"}`, join mode stays. |
| D7 | **Stale answers are ignored**: `invitePreviewed` applies only while `invite` is in join mode with the same `code`; otherwise it does nothing. Ok and error answers are stored in any stage then (incl. `rejoining`, so the preview shows when Main menu opens join mode, and `queued`, harmless under "Joining…"); only `gone` depends on the stage (D6). Every change builds a new `invite` object (the Ready card re-renders on identity). Paths that rebuild a join invite (`authFailed` while joining, private-match D12) keep its `preview`: the lookup is not repeated. |
| D8 (Q6) | **No own-invite detection** in the preview. |
| D9 | **JSON mirrored by hand** (CLAUDE.md Rules list gains it): the preview body in `server/src/gateway/invites.rs` (`Preview`) ↔ `client/src/net/invites.ts` (`InvitePreviewBody`, `parseInvitePreview`). |

## Expected behaviours (tests)

Matchmaker (`services/matchmaking.rs`):

- **P1** `invite_preview(code)` for an open invite → `Some((host display name, tc))`, the name the seat holds: `neo` for account `neo`, the cleaned name for a guest; lowercase/padded code works too.
- **P2** Unknown, used (after `join_invite`), cancelled (after `leave`) → `None`.
- **P3** Host receiver dropped → `None`, and the invite is still there (a following `join_invite` by someone else → `Err(Unavailable)` and removes it: the read did not).

Route (`gateway/invites.rs`, router tests with `oneshot`):

- **R1** An open invite (created through the matchmaker in `AppState`) → 200 `{"host":"alice","time_control":"3+2"}`.
- **R2** Unknown code → 404 `{"error":"invite not found"}`; also a code that is not 8 characters (`/api/invites/abc`); a lowercase code padded with `%20` finds the invite. Both answers carry `Cache-Control: no-store`.
- **R3** No token needed (no Authorization header) and a token is ignored.

Client REST (`client/src/net/invites.test.ts`, injected `fetch`):

- **N1** `parseInvitePreview({host:"neo", time_control:"3+2"})` → `{host:"neo", timeControl:"3+2"}`; missing or non-string fields → `null`.
- **N2** `previewInvite("ABCD2345", fetch)`: requests `/api/invites/ABCD2345` (code URI-encoded); 200 → `{ok:true, preview}`; 404 → `{ok:false, gone:true}`; 500, a throwing fetch, or a malformed 200 → `{ok:false, gone:false}`.

Client flow (`clientFlow.test.ts`):

- **F1** `inviteLink {code}` in the menu → `invite = {mode:"join", code, preview:{state:"loading"}}` and command `{type:"previewInvite", code}`; while rejoining → the same; in `queued` or `inMatch` → no invite, no command.
- **F2** `invitePreviewed` ok → `preview = {state:"ok", host:"neo", timeControl:"3+2"}`, and `view().invite` is a different object than before; error (`gone:false`) → `{state:"none"}`, still join mode. An ok answer while rejoining is kept and shows after `rejoinRejected` + `mainMenu`.
- **F3** `invitePreviewed` gone in the menu → `invite` null, note `This invite has expired or was already used`.
- **F4** gone while rejoining → `invite` null, no note; gone while the join is in flight (`queued`) → ignored (`invite` unchanged).
- **F5** an answer for another code, or after Dismiss → ignored.
- **F6** the private-match flow tests keep passing with the extra `preview` field (their `invite` expectations gain it; `npm test` is green only once they are updated, in the same slice).
- **F7** `authFailed` while joining keeps the preview (private-match F11 extended).

Manual (browser): open a link → "neo invited you · Blitz 3 + 2"; open a used link → normal card with the note; server stopped → join mode without preview.

## Edge cases and errors

- The invite is used or expires between the preview and the click: the join is refused as today (private-match D6).
- A malformed `?join=` never reaches the flow (private-match U1), so no lookup is made for it.
- Very long or odd path segments: the route uppercases and looks up; anything not open is 404.

## Affected files and interfaces

- `server/src/services/matchmaking.rs`: `pub fn invite_preview(&self, code: &str) -> Option<(String, TimeControl)>`.
- `server/src/gateway/invites.rs` (new): the route, `Preview { host, time_control }`; merged in `gateway::router`.
- `client/src/net/invites.ts` (new): `InvitePreviewBody`, `parseInvitePreview`, `previewInvite`, `InvitePreviewResult`.
- `client/src/game/clientFlow.ts`: `InvitePreview`, the `preview` field, `previewInvite` command, `invitePreviewed` event.
- `client/src/main.ts`: the command. `client/src/ui/menu.ts`, `client/index.html`: the preview line in join mode.
- Docs: `docs/plans/private-match.md` (D5's "No preview" and the #84 out-of-scope line point here), `docs/game-design.md` (Private match section), `CLAUDE.md` = `AGENTS.md` (current-code sentence and the Rules mirror list), `docs/architecture/README.md` (gateway REST list).

## Slices

`server` is a bin crate: the matchmaker function lands with its only caller, the route.

1. **Server**: `invite_preview` + route (P1–P3, R1–R3).
2. **Client REST**: `invites.ts` (N1, N2); no caller until slice 3, which `tsc` allows.
3. **Client flow + main.ts command**: F1–F6.
4. **Client UI**: in `#ready-join`, a `<p id="join-preview" class="m-note">` holding `<strong id="join-host"></strong> invited you · <span id="join-tc"></span>`, hidden unless `preview.state === "ok"`; texts set with `textContent` (manual check: a host named `<b>x</b>` shows as text); `npm run build`; manual check.
5. **Docs**.
