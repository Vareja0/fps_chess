# Plan: player hub — Home, Profile, History behind a hub bar; `GET /api/me`

Issue: #40. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Player hub**, **Hub bar**, **Home**, **Profile page**,
**Rating graph**, **Record**, **Win rate**, **Progress**, **Rating**, **Match history**, **History screen**, **Menu**,
**Account**, **Guest**, **Session token**), [plan history-screen](history-screen.md) (late-answer guard D5/D10, row
format D3, deterministic dates D12, textContent only D11), [plan match-history](match-history.md) (D6 error order,
D16 caller from the token), [plan accounts](accounts.md) (D10 cached summary), `docs/plans/cartoon-look.md`.
No new ADR: screens and a read endpoint are cheap to change.

## Goal

A logged-in player's menu becomes a **Player hub**: a **Hub bar** over **Home**, the **Profile page**, the **History
screen**, How to play and Settings. Rating, **Record** and **Win rate** come fresh from a new `GET /api/me`. Guests
keep today's menu, plus one nudge line.

## Out of scope

- Public profiles of other players, clicking an opponent (follow-up).
- Duel detail in the client (#41).
- A separate rating log; ratings older than the last 50 matches.
- A hamburger / mobile-specific layout (the bar wraps, D2).
- Changing `AccountSummary` on the wire (`join`/`assigned` keep it as is).

## Decisions

| # | Decision |
|---|---|
| D1 (Q1) | **Hub for accounts only.** Logged in: hub bar + Home + Profile + History (the #38 screen) + How to play + Settings. Guests: today's menu, unchanged except D8. |
| D2 (Q2) | **Hub bar** (`#hub-bar`), top of the page, shown exactly when an account is logged in and one of the hub pages (`menu` = Home, `profile`, `history`, `howto`, `settings`) is showing. Buttons in order: **Play** (accent), Home, Profile, History, How to play, Settings, Log out. The current page's button has `aria-current="page"`. It wraps onto two lines on a narrow window (`flex-wrap`), no hamburger. Play here does exactly what Home's Play does. |
| D3 (Q3) | **Draws counted.** Migration `0005_progress_drawn.sql`: `ALTER TABLE progress ADD COLUMN matches_drawn INTEGER NOT NULL DEFAULT 0`. `progress::Update` gains `drawn: bool` (score 0.5); `record_result` adds it (`matches_drawn = matches_drawn + $n`). Losses = played − won − drawn (clamped at 0). Draws before the migration count as losses (dev data only). |
| D4 (Q4) | **`GET /api/me`**, `Authorization: Bearer`. 200 `{"username", "member_since", "rating", "matches_played", "matches_won", "matches_drawn"}` (`member_since` = `accounts.created_at`, RFC 3339 UTC). Checks in order: account store or session store missing → 503 `{"error":"profile is unavailable"}`; missing/unknown token → 401 `{"error":"not logged in"}`; token for an account that no longer exists → 401 (same body); a failed read → 503 (same body). Route in a new `server/src/gateway/me.rs`. Read through `AccountStore::profile(id) -> Result<Option<Profile>, ProfileUnavailable>` (Pg: one `SELECT … FROM accounts a JOIN progress p`; the memory store answers from what it holds). `Profile` is mirrored by hand in `client/src/net/profile.ts` (`Profile`, `parseProfile`) and added to the CLAUDE.md/AGENTS.md mirror rule. |
| D5 (Q4) | **Fresh on every Home.** Each time Home shows while logged in (page load, after login, back from a match, Cancel in matchmaking, Back/Home from another hub page), the client fetches `GET /api/me` and `GET /api/me/matches?limit=5` in parallel. Until they answer, Home shows the cached summary (rating, played, won) and "Loading…" in the recent list. A fresh profile also refreshes the cached summary (`setAuth` with username, played, won, rating). A 401 from either logs out exactly like History (`logout-and-menu` → guest menu with "Login expired — play as guest"). Other errors: the stats keep the cached values and a note under them shows the error text; the recent list shows its own error text. |
| D6 (Q4) | **Late answers.** The `historyAction` guard (history-screen D10) is reused for every hub fetch: Home and Profile each number their opens; an answer renders only if its request is the latest of its page and that page still shows; a 401 for the current token logs out (and returns to the guest menu only if that page still shows). `historyAction`'s `historyVisible` input is renamed `visible` (same meaning: the asking page shows). |
| D7 (Q5) | **Rating graph** on the Profile page, from `GET /api/me/matches?limit=50`. Points: entries oldest first; skip entries with a null rating; the first kept entry contributes its `rating_before` then its `rating_after`, every later one its `rating_after`. Fewer than 2 points → the note "Play a match to see your rating over time" instead of the graph. Drawn as inline SVG (`viewBox 0 0 300 120`, 8 px padding) with a polyline: x evenly spaced, y scaled between the lowest and highest rating (all equal → a flat line through the middle); the lowest and highest ratings are labelled. Colours from the cartoon palette (`--accent`). Pure maths in `client/src/ui/graph.ts` (`ratingPoints`, `graphLine`). |
| D8 (Q8) | **Guest nudge:** one line above the guest login form, "Log in to keep your rating and match history", hidden when logged in. |
| D9 (Q6) | **Home's recent matches:** the last 5, same row builder and look as History (`historyRow`, `historyItem`), with a "See all" button opening History. Empty → "No matches yet". |
| D10 (Q7) | **Numbers:** win rate = `round(100 · won / played)` + `%`; "—" when played is 0. Record text `12 W · 5 L · 2 D`. Member since `Nov 2026` from the UTC month/year of `member_since` with the fixed month names of `text.ts` (no locale month names). |
| D11 | **Home layout (logged in):** the existing `#menu` screen: title, a stats block (big rating, record, win rate), the big Play button, the recent list with "See all". Its How to play, Settings, History and Log out buttons are hidden when logged in (they live in the bar); guests still see How to play and Settings there. |
| D12 | **Profile page** (`#profile`, new screen): username, "Member since …", rating, record, win rate, the graph (or its note), a status line ("Loading…" / error text). Opened from the bar; no Back button (the bar is the way out). How to play, Settings and History keep their Back buttons; Back goes Home. |
| D13 | **Text only via `textContent`** (usernames are user-supplied); the SVG is built with `createElementNS`, numbers only. |
| D14 | **Docs:** CLAUDE.md + AGENTS.md (identical): current-code line mentions the hub and `GET /api/me`; mirror rule gains `Profile` ↔ `client/src/net/profile.ts`. |

## Expected behaviours (tests)

Server:

- S1 (`progress` tests): a draw gives both accounts `drawn: true, won: false`; a win gives `drawn: false` to both.
- S2 (`gateway/me.rs` tests, memory stores): a logged-in account → 200 with exactly the documented JSON (member_since RFC 3339).
- S3: no token, an unknown token, `Basic …` → 401 `{"error":"not logged in"}`; a token whose account the store no longer has → 401.
- S4: no account store, no session store, a failing store → 503 `{"error":"profile is unavailable"}`; no store + no token → 503 (stores are checked first).

Client (Vitest, node):

- P1 (`net/profile.test.ts`): `parseProfile` accepts the documented shape and rejects a missing or mistyped field; `fetchProfile` maps a rejected fetch → "Can't reach the server", 401 → expired, 503 → "Your profile is unavailable", other non-ok or a malformed 200 → "Something went wrong" (as `fetchHistory`).
- P2 (`text.test.ts`): `recordText` → `12 W · 5 L · 2 D`, losses never below 0; `winRateText` → `63%` for 12/19, `—` for 0 played, `100%`, `0%`; `memberSinceText("2026-11-21T10:00:00Z")` → `Nov 2026`, and `2026-12-31T23:30:00Z` → `Dec 2026` whatever the local time zone (UTC).
- P3 (`graph.test.ts`): `ratingPoints` over newest-first entries → oldest-first ratings (before of the oldest kept, then afters); null-rated entries skipped; no rated entry → `[]`; one rated entry → `[before, after]`.
- P4: `graphLine([1200, 1216, 1199], 300, 120, 8)` → x 8, 150, 292; highest rating at y 8, lowest at y 112; equal ratings → y 60 for all.
- P5 (`history.test.ts`): the renamed `visible` input keeps every existing `historyAction` case.

Manual (browser, done by the user: this machine has no browser automation):

- M1: guest sees the old menu plus the nudge line; can play as before.
- M2: log in → hub bar + Home with fresh rating/record/win rate and up to 5 recent matches; See all → History.
- M3: bar on Home, Profile, History, How to play, Settings; current page marked; Play from any page queues.
- M4: Profile shows member since, record and a rating graph after ≥ 1 match; a new account shows the note.
- M5: after a match, Main menu → Home shows the new rating without reloading.
- M6: narrow window → the bar wraps, nothing overflows.
- M7: expire the session in Redis, open Home → back to the guest menu with "Login expired — play as guest".

## Affected files

- Server: `migrations/0005_progress_drawn.sql`; `services/progress.rs` (`Update.drawn`, SQL); `services/accounts.rs` (`Profile`, `ProfileUnavailable`, `AccountStore::profile`, Pg + memory); `gateway/me.rs` (new), `gateway/mod.rs` (merge routes).
- Client: `net/profile.ts` (new) + test; `net/history.ts` (`visible` rename); `ui/graph.ts` (new) + test; `ui/text.ts` (`recordText`, `winRateText`, `memberSinceText`) + test; `ui/menu.ts` (bar, Home stats + recent, Profile page, nudge); `index.html` (bar, Home blocks, `#profile`, CSS); `main.ts` (hub flow D5, D6).
- `GLOSSARY.md` (done), `CLAUDE.md` + `AGENTS.md`.

## Slices

1. Server: draws counted (S1) + migration.
2. Server: `AccountStore::profile` + `GET /api/me` (S2–S4).
3. Client: `net/profile.ts` (P1) + `historyAction` rename (P5).
4. Client: text helpers (P2) and graph maths (P3, P4).
5. Client DOM: hub bar, Home stats + recent list, nudge, Profile page; `main.ts` flow (D5, D6); docs (D14). Build + manual M1–M7 by the user.
