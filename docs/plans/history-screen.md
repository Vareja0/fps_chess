# Plan: history screen — browse your match history from the menu

Issue: #38 (follow-up of #31; #40's player hub will reuse this screen as its History page). Relies on:
[GLOSSARY.md](../../GLOSSARY.md) (**History screen**, **Match history**, **Menu**, **Account**, **Guest**, **Result**,
**Rating**, **Session token**), [plan match-history](match-history.md) (D5–D7: the `GET /api/me/matches` contract),
[plan accounts](accounts.md) (D2 expired-token flow, D15 client token cache, `net/auth.ts` injected-fetch pattern),
[plan interface](interface.md) (D3 menu screens). No ADR: a client screen is cheap to change.

## Goal

A logged-in player opens a **History screen** from the main menu and sees their 20 most recent matches, newest first.

## Out of scope

- The #40 hub layout and navigation.
- Refreshing the menu's rating/record line (stays the copy cached at login; #40's `GET /api/me`).
- Pagination or "load more".
- Clicking an opponent to see a profile.
- Any server behaviour change (only a comment on the server side, D9).
- A request timeout: a hung request leaves "Loading…" until the player presses Back, which always works (D6).

## Decisions

| # | Decision |
|---|---|
| D1 (Q1) | **A standalone menu screen**, built so #40 can reuse it later. #40's issue text now says it builds on #38. |
| D2 (Q2) | **Entry point: a History button** (`#menu-history`) in the main menu, shown only when logged in, next to Log out. It is hidden for guests, toggled in `Menu.setAccount` the same way as Log out. |
| D3 (Q3) | **One row per match**, newest first, with five parts. `badge`: `W` / `L` / `D` with a colour class (`tone`) `win` / `loss` / `draw`. `opponent`: the opponent's name, plus a "guest" tag when `opponent.account` is false (this also shows for an account deleted since, match-history D11; that is not a bug). `reason`: told from the caller's side (D13). `rating`: `+16 → 1216`, `-8 → 1192` or `0 → 1200`; a `+` only for a positive change, an ASCII `-` for a negative one, plain `0` for none; `—` when either rating is null. `when`: `finished_at` in local time, formatted `21 Nov, 14:30` (built per D12). |
| D4 (Q4) | **20 matches**: the request is `GET /api/me/matches` with no `limit` (the server's default is 20). |
| D5 (Q5) | **401 means the login expired.** Same as `auth_failed` today: clear the cached auth (`setAuth(null)`) and return to the main menu with the note "Login expired — play as guest". |
| D6 (Q6) | **States.** While loading, the status says "Loading…" and the list is empty. An empty list says "No matches yet". 503 says "Match history is unavailable". A network failure says "Can't reach the server". Any other status, or a malformed body, says "Something went wrong". A Back button is always shown. The list is fetched each time the screen opens; nothing is cached. |
| D7 (Q7) | **Menu stats are not refreshed** (out of scope). |
| D8 | **Same seams as accounts.** `client/src/net/history.ts` is pure apart from the injected `fetch` (as `net/auth.ts` is) and is tested in node. Row text is a pure function in `ui/text.ts`. The DOM in `ui/menu.ts` and the wiring in `main.ts` are checked by hand, as the existing menu is. |
| D9 | **The REST entry type is mirrored by hand.** `HistoryEntry` in `net/history.ts` mirrors the server's `services::history::HistoryEntry` JSON (match-history D7). It is not part of `protocol.ts`/`protocol.rs` (REST, like `auth.ts`). A comment at both ends names the other. |
| D10 | **A stale response is dropped, and a stale 401 never logs out a newer login.** If Back is pressed (or the screen is opened again) before a request answers, the old answer is not rendered. `main.ts` numbers each open and remembers the token it sent. A pure `historyAction(result, request, now)` in `net/history.ts` decides what to do with an answer. `request` is `{seq, token}`; `now` is `{latestSeq, token, historyVisible}`, where `token` is the current login's token or null. Its answers are `"render"`, `"logout-and-menu"`, `"logout"` or `"ignore"`. An expired answer logs out only if `now.token === request.token`. If that request is also the latest and History is visible, it also goes to the menu (`logout-and-menu`). Otherwise it is `logout` alone, or `ignore` when the token differs. Any other answer is `render` only when the request is the latest and History is visible, and `ignore` otherwise. `onHistoryOpen` does nothing when there is no login (the button is hidden then anyway). |
| D11 | **Text is set with `textContent` only**, as the rest of the menu does: opponent names are user-supplied. |
| D12 | **Date formatting takes an optional `timeZone`** (default: the browser's), so tests pin `"UTC"`. ICU's English month names and punctuation vary by version (`Sept`, a missing comma), so the date is built from `Intl.DateTimeFormat("en-US", {timeZone, day: "numeric", month: "numeric", hour: "2-digit", minute: "2-digit", hourCycle: "h23"}).formatToParts` numeric parts plus a fixed `Jan…Dec` array → `21 Nov, 14:30`. |
| D13 | **The reason is told from the caller's side**, because the stored reason is the match's own, not the caller's. A history-specific table in `text.ts`: `opponent_left` → win "opponent left" / loss "you left"; `resignation` → win "opponent resigned" / loss "you resigned"; `timeout` → win "opponent ran out of time" / loss "you ran out of time". Every other reason, and every draw, uses the existing `REASON_TEXT` words, which are now exported as a lookup `reasonText(reason)`. |
| D14 | **Parsing validates every field.** `id`, `opponent.name`, `started_at` and `finished_at` are strings; the two dates must parse (`!isNaN(Date.parse(...))`). `color` is `white`/`black`. `result` is `win`/`loss`/`draw`. `reason` is one of the 11 `ResultReason` values. `opponent.account` is a boolean. Each rating is a number or null, independently; `historyRow` shows `—` if either is null. Any failure rejects the whole body (`null`). |
| D15 | **Status first, then body.** As in `auth.ts`: the body is read with `res.json().catch(() => null)`; 401 → expired and 503 → unavailable whatever the body; only a 200 has its body parsed. |

## Interfaces

`client/src/net/history.ts`:

```ts
/** Mirrors the server's match-history entry JSON (plan match-history D7). */
export interface HistoryEntry {
  id: string; color: Color; opponent: { name: string; account: boolean };
  result: "win" | "loss" | "draw"; reason: ResultReason;
  rating_before: number | null; rating_after: number | null;
  started_at: string; finished_at: string;
}
export type HistoryResult =
  | { ok: true; matches: HistoryEntry[] }
  | { ok: false; expired: true }
  | { ok: false; expired: false; error: string };
export function parseHistory(body: unknown): HistoryEntry[] | null;   // null if malformed
export async function fetchHistory(token: string, fetchImpl?: typeof fetch): Promise<HistoryResult>; // never throws
export type HistoryAction = "render" | "logout-and-menu" | "logout" | "ignore";
export function historyAction(result: HistoryResult,
  request: { seq: number; token: string },
  now: { latestSeq: number; token: string | null; historyVisible: boolean }): HistoryAction;
```

`client/src/ui/text.ts`:

```ts
export interface HistoryRow { badge: "W" | "L" | "D"; tone: "win" | "loss" | "draw";
  opponent: string; guest: boolean; reason: string; rating: string; when: string }
export function historyRow(entry: HistoryEntry, timeZone?: string): HistoryRow;
export function reasonText(reason: ResultReason): string;   // the existing REASON_TEXT, exported
```

`client/src/ui/menu.ts`:
- `MenuHandlers.onHistoryOpen(): void`
- `Menu.showHistoryLoading()`, `Menu.showHistory(rows: HistoryRow[])` (empty → "No matches yet"), `Menu.showHistoryError(text)`, `Menu.historyVisible(): boolean`
- Back (`#history-back`) returns to the main menu through `main.ts` (`menu.showMenu(storedName)`, no note). A `logout` decided by `historyAction` calls `setAuth(null)`, which calls `menu.setAccount(null)` and so hides the History button wherever the player is.
- `MenuHandlers.onHistoryBack(): void`.

`client/index.html`: the `#menu-history` button, a `#history` screen (`.screen`) with `#history-status`, `#history-list` and `#history-back`, and CSS for rows (badge colours from the existing palette variables).

## Expected behaviours (test cases)

Vitest (node):

- N1. `parseHistory`:
  - `{matches: [entry]}` with a well-formed entry → `[entry]`; `{matches: []}` → `[]`.
  - `null`, `{}`, `{matches: "x"}` → `null`.
  - An entry with `result: "won"`, a missing `opponent.name`, `rating_before: "1200"` or a non-string `finished_at` → `null` (the whole body is rejected).
  - `reason: "nope"`, `color: "red"`, `finished_at: "not a date"` or `opponent.account: "yes"` → `null`.
  - `rating_before: null` and `rating_after: null` are accepted, together or alone.
- N2. `fetchHistory("tok", fake)`:
  - Calls `GET /api/me/matches` with no query string; `new Headers(init.headers).get("authorization")` is `Bearer tok`.
  - 200 with a good body → `{ok: true, matches}`.
  - 401, with an empty body or a non-JSON body → `{ok: false, expired: true}`.
  - 503 → error "Match history is unavailable".
  - 500 → "Something went wrong".
  - A fetch that rejects → "Can't reach the server".
  - 200 with a malformed body, or a non-JSON body → "Something went wrong".
- T1. `historyRow(entry, "UTC")`:
  - A win, 1200 → 1216, finished `2026-11-21T14:30:05Z` against account "trinity" by checkmate → `{badge: "W", tone: "win", opponent: "trinity", guest: false, reason: "checkmate", rating: "+16 → 1216", when: "21 Nov, 14:30"}`.
  - A loss 1200 → 1192 → `L`, `loss`, `-8 → 1192`.
  - A draw with no change → `D`, `draw`, `0 → 1200`.
  - A guest opponent → `guest: true`.
  - `opponent_left`: win → "opponent left", loss → "you left". `resignation`: win → "opponent resigned", loss → "you resigned". `timeout`: win → "opponent ran out of time", loss → "you ran out of time". A draw by `draw_agreement` → "agreement".
  - Either rating null → `rating: "—"`.
  - `2026-01-03T00:05:00Z` → `3 Jan, 00:05` (midnight must be `00`, not `24`). `2026-09-09T23:59:00Z` → `9 Sep, 23:59`. The same instant with `timeZone "Asia/Tokyo"` → `10 Sep, 08:59`.
- G1. `historyAction`. Request `{seq: 2, token: "a"}`, now `{latestSeq: 2, token: "a", historyVisible: true}`:
  - ok → `render`; error → `render`; expired → `logout-and-menu`.
  - With `latestSeq: 3`: ok → `ignore`; error → `ignore`; expired → `logout`.
  - With `historyVisible: false`: ok → `ignore`; error → `ignore`; expired → `logout`.
  - With `token: "b"` (logged in again since): expired → `ignore`; ok with `latestSeq: 2` and visible → `render`; ok with `latestSeq: 3` → `ignore`.
  - With `token: null` (logged out since): expired → `ignore`.

Manual (`docker compose up -d`, server, `npm run dev`):

- M1. As a guest, no History button. After logging in, History shows. After logging out, it hides again.
- M2. A fresh account → History → "Loading…" then "No matches yet". Back → main menu.
- M3. The main-menu rating line stays as cached at login (D7). After playing an account-vs-guest match and an account-vs-account match, History lists both, newest first, with W/L/D colours, the "guest" tag, the reason, the rating change and the local time.
- M4. Delete the Redis session key → History → back on the main menu with "Login expired — play as guest". The History button is hidden.
- M5. Go offline in devtools → History → "Can't reach the server" (a stopped server behind the Vite proxy gives a 5xx instead: "Something went wrong"). Stop Postgres only (server keeps running) → "Match history is unavailable".
- M6. Open History, press Back, log out and log in as another account before the first request answers: the new login survives. Open History and press Back immediately (throttle the network in devtools): the main menu stays; the late answer does not reopen History.
- M7. A display name with markup (a guest named `<b>x</b>` is sanitised server-side; an account name can't contain it) renders as text.

## Edge cases and errors

- A stale answer after Back (D10).
- Ratings null for a missing progress row (match-history D3) → `—`.
- The server returns at most 20, so the client never truncates.
- A 401 can come from a transient Redis read failure (the server can't tell it from an unknown token); the client logs out, as it does for `auth_failed`. Accepted.
- A malformed body is a whole-body failure, not partial rows: it can only come from a mismatched server.

## Affected files

- `client/src/net/history.ts` (new), `client/src/net/history.test.ts` (new).
- `client/src/ui/text.ts` (`historyRow`, `HistoryRow`) and `client/src/ui/text.test.ts`.
- `client/src/ui/menu.ts` (button, screen, handler).
- `client/src/main.ts` (`onHistoryOpen` wiring, request numbering, 401 → logout).
- `client/index.html` (markup and CSS).
- `server/src/services/history.rs`: a one-line comment pointing to the client mirror (D9).
- `CLAUDE.md` and `AGENTS.md`: add the `HistoryEntry` REST mirror to the hand-mirrored list.
- `GLOSSARY.md`: **History screen**, and the **Menu** entry mentions History (done).

## Slices (vertical, each green and committed)

1. **Fetch, parse and the answer guard** (`net/history.ts`, N1, N2, G1). The mirror comment goes on the server side, and the CLAUDE.md/AGENTS.md mirror line is added.
2. **Row text** (`historyRow`, `reasonText`, T1).
3. **Screen.** Markup, CSS, the `Menu` methods, Back and the button toggle (D2, D6). Checked with `npm run build` and M1.
4. **Wiring.** `main.ts`: `onHistoryOpen` and `onHistoryBack`, request numbering, `historyAction`, 401 → logout (D5, D10). Then M2–M7.
