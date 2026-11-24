# Plan: duel detail on the History screen

Issue: #41 (follow-up of #39 and #38). Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Duel record**, **Accuracy**,
**Match history**, **Duel**, **Attacker**, **Defender**, **Health**, **Shot**, **Hit**, **Arena**), [plan
duel-detail](duel-detail.md) (D3 endpoint and errors, D4 the duel JSON from the caller's side), [plan
history-screen](history-screen.md) (rows, D14 strict parsing), [plan client-flow](client-flow.md) (the pure
`ClientFlow`, fetch commands, seq rule D7). No new ADR and no new glossary term: the client only shows an existing
**Duel record**.

## Goal

On the History screen a logged-in player opens one of their matches and sees its duels in order: the capture move,
both pieces, the arena, who won and why, the fight time, final healths, and each side's shots, hits and accuracy.

## Out of scope

- Any server or JSON change (D7): `GET /api/me/matches/{id}` is used exactly as #39 shipped it.
- Home's "last matches" rows: they stay unclickable (D1).
- A separate match screen, replays, a board diagram, damage numbers.
- Full SAN (disambiguation, check, mate): no board position is known (D2).

## Decisions

| # | Decision |
|---|---|
| D1 (Q1) | **Expand in place, History screen only.** Each History row becomes a `<button>` with `aria-expanded`; clicking it opens the match's duels under the row. At most one match is open: opening another closes the first; clicking the open one closes it. Home's recent list keeps plain rows. DOM (History only): `<li data-id="<match id>">` holds a `<button class="row" aria-expanded>` with the row's spans; while open, `aria-controls="duels-<index in list>"` and a sibling `<div id="duels-<index>" role="region" aria-label="Duels">` that holds either the status line (D5) or the duel list (`<ol>`, one `<li>` per duel). Keyboard: native button (Enter/Space). After a re-render the focused row's button is focused again (found by `data-id`). Home keeps `historyItem(row)` unchanged (called as `rows.map((r) => historyItem(r))`); History uses a separate `historyMatchItem(row, id, index, open)`. |
| D2 (Q2) | **Move notation**: short capture notation from the attacker's piece and the move: piece letter (`K Q R B N`) + `x` + target square (`Nxd5`); a pawn uses its from-file letter (`exd5`); a promotion appends `=` + letter (`exd8=Q`). No disambiguation, check or mate sign. En passant is still `exd6` (the target square of the move). Castling is never a capture, so it never appears. The title is numbered by duel order: `1. Nxd5`. The attacker's piece is `you.piece` when `role` is `attacker`, else `opponent.piece`. |
| D3 (Q3) | **One duel, three lines.** (a) title `1. Nxd5 · Crucible`, a badge `Won`/`Lost` (tone `win`/`loss`) and the reason: `eliminated`, `time up`, and for `abandoned` `opponent didn't return` when won, `you didn't return` when lost. (b) `Your knight (attacker) vs their pawn · 0:42`. (c) two stat lines: `You 100 HP · 8/12 hits (67%)` and `Them 0 HP · 3/10 hits (30%)`. If hits exceed shots (should not happen) the raw percentage shows. Accuracy = `Math.round(100 · hits / shots)` %, and with 0 shots the part reads `0/0 hits (—)`. Fight time `m:ss` from `duration_ms`, seconds floored (60000 → `1:00`, 999 → `0:00`); minutes may pass 59, no hours. `Won`/`Lost` is the server's `won` as sent; on a timeout a health tie goes to the defender (server `Combat::timeout`), the client does not recompute it. The arena label is the id with its first character uppercased (`crucible` → `Crucible`; any text accepted, including retired ids from old matches, `crypt` → `Crypt`; an empty arena drops the ` · ` and the label from the title). Damage is not shown. |
| D4 (Q4) | **Fetch on first open, cached per page visit, through `ClientFlow`.** New event `{type:"toggleMatch"; id}`. Opening a match whose detail is not cached sends a `fetch` command with `{page:"history", half:"detail", what:"detail", id, token, seq}` (seq = the History page's current seq, not bumped). The answer is cached by `id` if its seq is still the page's current one and the screen is History (the existing `current` rule); otherwise dropped. Opening a cached match sends nothing. Opening the History page (`openPage history`) clears the cache and closes any open match. The adapter (`main.ts`) calls `fetchMatchDetail` for `what: "detail"`. |
| D4a | **Detail state (flow).** `details: Map<id, Half<MatchDetail>>` holds only `loading` (a fetch in flight) and `ok` entries; `openId: string \| null`; `openError: string \| null` (the open match's last error). Rules: **toggle X** — ignored unless logged in, the screen is History and `history` is `ok` with an entry whose `id` is X; if X is open → close (`openId = null`, `openError = null`); else open X (`openError = null`) and, only when `details` has no entry for X, set it `loading` and send the fetch (reopening a match still loading sends nothing). **Current ok answer for X** → `details[X] = ok` (whether or not X is open). **Current error answer for X** → delete `details[X]`; if X is open, `openError = text`; otherwise dropped. **Not current** (seq or screen changed) → dropped, as today. A `detail` answer never touches `history`, `home` or `profile`. `openPage history`, `setAuth` (login, logout, expiry) clear `details`, `openId` and `openError`. Leaving History (another page, a match) leaves them as they are: they are unseen there, and the next `openPage history` resets them; `historyOpen` in the view keeps its value meanwhile. |
| D5 (Q5) | **States in the open row**: `Loading…`; ok with duels → the duel list; ok with `duels: []` → `No duels in this match`; 401 → log out exactly as a list 401 (the current/not-current split of `answered`); 404 → `Match not found`; 503 → `Match history is unavailable`; network failure → `Can't reach the server`; malformed body or any other status → `Something went wrong`. An error is **not** cached: closing and reopening the row fetches again. |
| D6 (Q6) | **Parser and mirror.** `client/src/net/history.ts` gains `DuelEntry`, `MatchDetail` (`HistoryEntry` fields + `duels: DuelEntry[]`), `parseMatchDetail(body): MatchDetail \| null`, `fetchMatchDetail(token, id, fetchImpl = fetch): Promise<MatchDetailResult>` (never throws). Strict as `parseHistory`: the entry fields parse as a list entry, `duels` must be an array and one bad duel makes the whole body `null`. A duel: `order` positive integer; `move` `{from:{file,rank}, to:{file,rank}, promotion}` with integer squares 0–7 and `promotion` `null` or any piece kind (the letter table covers all six); `arena` string; `role` `attacker`/`defender`; `won` boolean; `reason` `eliminated`/`timeout`/`abandoned`; `duration_ms` non-negative integer; `you`/`opponent` each `{piece, health, shots, hits}` (the server also sends `damage`, deliberately not mirrored) with `piece` a piece kind and `health`, `shots`, `hits` non-negative integers; `damage` is not read: a body with it missing or odd still parses. Extra fields are ignored. The entry fields reuse the list's `parseEntry` (made module-local reusable, not exported); a bad entry field blanks the detail too, intended, as history-screen D14. Squares are `{file, rank}` 0–7 as `shared::chess::Square`. The id goes into the URL with `encodeURIComponent`. CLAUDE.md/AGENTS.md mirror rule gains `MatchDetail`/`DuelView` in `server/src/services/history.rs` ↔ `MatchDetail`/`DuelEntry`/`parseMatchDetail` in `client/src/net/history.ts`. |
| D7 (Q7) | **No server change.** |
| D8 | **View shape.** `FlowView.historyOpen: { id: string; detail: Half<MatchDetail> } \| null`: `null` when none is open; else `detail` = `{state:"error", text: openError}` if set, else `details[openId]`. The flow keeps it as a field rebuilt only when `openId`, `openError` or the open id's entry changes, so its identity changes exactly when the open row must re-render (`menu.ts` compares `last.historyOpen !== view.historyOpen`, like `history`). |
| D9 | **Formatting is pure** in `client/src/ui/text.ts`: `openMatchText(half): string \| null` (the D5 status line: `Loading…`, the error text, `No duels in this match`, or `null` when there are duels to list), `duelNotation(duel)`, `duelRows(detail): DuelRow[]` with `DuelRow { title, tone: "win"\|"loss", outcome, reason, matchup, you, them }` (`outcome` `Won`/`Lost`; `matchup` line (b); `you`/`them` the stat lines). `menu.ts` only builds DOM from them (textContent only). |

## Expected behaviours (tests)

Net (`client/src/net/history.test.ts`):

- N1: the documented body (an entry + two duels, one with a promotion) → `parseMatchDetail` returns all fields, duels in order.
- N2: `duels: []` → a detail with no duels; a duel without `damage` (or `damage: "x"`) still parses.
- N3: each of: missing `duels`, `duels` not an array, a duel with `order` 0 / 1.5, a square 8 or −1, `promotion: "emperor"`, `role: "bystander"`, `won: "yes"`, `reason: "draw"`, negative `duration_ms`, `you.piece` unknown, negative `opponent.hits`, a bad entry field (e.g. `color: "red"`) → `null`.
- N4: `fetchMatchDetail` calls `/api/me/matches/<id>` (id URL-encoded) with `authorization: Bearer <token>`; 200 good body → `{ok:true, detail}`; 401 → `{ok:false, expired:true}`; 404 → error `Match not found`; 503 → `Match history is unavailable`; 500 → `Something went wrong`; malformed 200 → `Something went wrong`; fetch rejects → `Can't reach the server`.

Text (`client/src/ui/text.test.ts`):

- T1: notation: knight b4 capturing on d5 → `Nxd5`; en passant e5→d6 → `exd6`; pawn e4→d5 → `exd5`; pawn e7→d8 promotion queen → `exd8=Q`; each piece letter K Q R B; the attacker piece is taken from `opponent` when `role` is `defender`.
- T2: a won attacker duel by elimination → title `1. Nxd5 · Crucible`, tone `win`, outcome `Won`, reason `eliminated`, matchup `Your knight (attacker) vs their pawn · 0:42` (42 500 ms), you `You 100 HP · 8/12 hits (67%)`, them `Them 0 HP · 3/10 hits (30%)`.
- T3: a lost defender duel → matchup `Your pawn (defender) vs their knight · …`, tone `loss`, outcome `Lost`; a defender duel won by `timeout` with equal health 40/40 (tie to the defender) → `Won`, `time up`.
- T4: reasons: `timeout` → `time up`; `abandoned` won → `opponent didn't return`, lost → `you didn't return`.
- T5: 0 shots → `0/0 hits (—)`; 1/3 → `(33%)`; 2/3 → `(67%)`.
- T6: time: 3 600 000 → `60:00`; 60000 → `1:00`; 999 → `0:00`; 0 → `0:00`; 125 000 → `2:05`.
- T7: arena label: `monolith` → title `1. Nxd5 · Monolith`; `crypt` → `… · Crypt`; an empty arena → title `1. Nxd5` (no separator).
- T8: `duelRows` keeps the server's order and numbering from `order`.
- T9: `openMatchText`: loading → `Loading…`; error → its text; ok with no duels → `No duels in this match`; ok with duels → `null`.

Flow (`client/src/game/clientFlow.test.ts`), logged in, on the History page with its list loaded:

- F1: `toggleMatch m1` → one `fetch` command `{page:"history", half:"detail", what:"detail", id:"m1", token, seq}` with the page's seq; view `historyOpen = {id:"m1", detail: loading}`.
- F2: its ok answer → `historyOpen.detail` ok with the detail.
- F3: `toggleMatch m1` again → `historyOpen` null, no command; again → open, ok from cache, no command.
- F4: `toggleMatch m2` while m1 open → m2 open (fetch for m2), m1 closed; back to m1 → cached, no fetch.
- F5: an error answer → `historyOpen.detail` error with its text; close + reopen → a new fetch (errors not cached).
- F6: answer after `openPage history` again (seq bumped) → dropped; the reopened page has `historyOpen` null and an empty cache (toggling m1 fetches again).
- F7: answer after leaving to Profile → dropped (no cache entry; back on History toggling fetches).
- F8: an expired (401) detail answer while current → logged out, menu with the expired note (as a list 401); not current → `expired` path as for the list.
- F9: an answer for m1 arriving while m2 is open → cached for m1; m2 still loading; opening m1 shows it without a fetch.
- F10: `toggleMatch` when not logged in, not on History, while the list is loading or in error, or with an id not in the list → ignored (no command, view unchanged).
- F11: close m1 while loading, reopen → no second fetch, still loading; its answer then shows.
- F12: an error answer for m1 while m2 is open → dropped: m2 unaffected; opening m1 fetches again.
- F13: logout while m1 is open with a cached detail, log in again (same or other account), open History → `historyOpen` null and toggling m1 fetches.
- F14: view identity: two `view()` calls with no event between give the same `historyOpen` object; an answer for a non-open id keeps it; an answer for the open id changes it.

Manual (dev stack, two accounts): play a match with two captures (one duel timed out), open it on History → two duels, mirrored for the other account; an old match → `No duels in this match`; stop the server and open another row → `Can't reach the server`, reopen after restart → loads.

## Affected files and interfaces

- `client/src/net/history.ts`: `DuelEntry`, `MatchDetail`, `MatchDetailResult`, `parseMatchDetail`, `fetchMatchDetail` (D6).
- `client/src/ui/text.ts`: `duelNotation`, `DuelRow`, `duelRows` (D9).
- `client/src/game/clientFlow.ts`: `FlowEvent` `toggleMatch`; `FetchRequest` becomes a union: today's shape, or `{page:"history"; half:"detail"; what:"detail"; id: string; token; seq}` (so `what:"detail"` always has an `id`); `answered` handles the `detail` half before the shared `half()` helper; `answered` result union adds `MatchDetailResult`; `FlowView.historyOpen` (D8); cache map.
- `client/src/main.ts`: `answer` calls `fetchMatchDetail` for `what: "detail"`.
- `client/src/ui/menu.ts`: History rows as buttons (D1 DOM), the open row's duel list / status, re-rendered when `history` or `historyOpen` changes; Home rows unchanged.
- `client/index.html`: CSS for the clickable row and duel list, colours only from the theme variables (`var(--…)`; `uiTheme.test.ts` guards themed colours).
- `CLAUDE.md` + `AGENTS.md` (identical): mirror rule (D6), current-code line mentions the duel detail on History.
- `GLOSSARY.md`: **History screen** definition gains "opening a match shows its **Duel record**s".
- No edits to `docs/plans/duel-detail.md` or `history-screen.md`.

## Slices

1. Net: `parseMatchDetail` (N1–N3), then `fetchMatchDetail` (N4); the CLAUDE.md/AGENTS.md mirror-rule line (identical files).
2. Text: notation (T1), then `duelRows` (T2–T8), `openMatchText` (T9).
3a. Flow: open/close + fetch (F1, F3, F10, F11).
3b. Flow: answers and cache (F2, F4, F5, F9, F12, F14).
3c. Flow: staleness and expiry (F6–F8, F13).
4. Adapter: `main.ts` calls `fetchMatchDetail` for `what: "detail"`; `npm run build`.
5. DOM + CSS: `historyItem` open variant, the duel list, `menu.ts` re-render rule, `index.html` CSS; `npm test` (uiTheme) + build; manual check.
6. Docs: CLAUDE.md and AGENTS.md current-code line (GLOSSARY already edited during planning). DOM behaviour (D1 structure, focus, re-render) has no automated test (no DOM in Vitest): it is checked by hand.
