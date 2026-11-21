# Plan: player hub — Home, Profile, History behind a hub bar; `GET /api/me`

Issue: #40. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Player hub**, **Hub bar**, **Home**, **Profile page**,
**Rating graph**, **Record**, **Win rate**, **Progress**, **Rating**, **Match history**, **History screen**, **Menu**,
**Account**, **Guest**, **Session token**), [plan history-screen](history-screen.md) (late-answer guard D5/D10, row
format D3, deterministic dates D12, textContent only D11), [plan match-history](match-history.md) (D6 error order,
D16 caller from the token), [plan accounts](accounts.md) (D10 cached summary, changed here by D16),
`docs/plans/cartoon-look.md`. No new ADR: screens and a read endpoint are cheap to change.

## Goal

A logged-in player's menu becomes a **Player hub**: a **Hub bar** over **Home**, the **Profile page**, the **History
screen**, How to play and Settings. Rating, **Record** and **Win rate** come fresh from a new `GET /api/me`. Guests
keep today's menu, plus one nudge line.

## Out of scope / non-goals

- Public profiles of other players, clicking an opponent (follow-up).
- Duel detail in the client (#41).
- A separate rating log; ratings older than the last 50 matches.
- A hamburger / mobile-specific layout (the bar wraps, D2).
- Changing `AccountSummary` on the wire (`join`/`welcome` keep it as is).
- Back-filling draws played before this change: they stay counted as losses (D3).
- Automated tests of DOM code (`menu.ts`, `main.ts`, `index.html`): checked by hand (M1–M8), as for #38.

## Decisions

| # | Decision |
|---|---|
| D1 (Q1) | **Hub for accounts only.** Logged in: hub bar + Home + Profile + History (the #38 screen) + How to play + Settings. Guests: today's menu, unchanged except D8. |
| D2 (Q2) | **Hub bar** (`#hub-bar`, a separate element, not a `.screen`), top of the page. Buttons in order: **Play** (accent), Home, Profile, History, How to play, Settings, Log out. It wraps onto two lines on a narrow window (`flex-wrap`), no hamburger. Visibility and the current page come from a pure rule, `hubBar(screen, loggedIn) -> {visible, current}` in `client/src/ui/hub.ts`: visible exactly when logged in and `screen` is one of the hub pages `menu` (Home), `profile`, `history`, `howto`, `settings`; `current` is that page (`null` when hidden). `Menu.showOnly` applies it on every screen change (so matchmaking, splash, rejoining and the game hide it), setting `aria-current="page"` on the current page's button. The bar's Play and Home's Play both call `onPlay("")`; the bar is hidden while queued, so it cannot queue twice. |
| D3 (Q3) | **Draws counted.** Migration `0005_progress_drawn.sql`: `ALTER TABLE progress ADD COLUMN matches_drawn INTEGER NOT NULL DEFAULT 0`. `progress::Update` gains `drawn: bool` (`score == 0.5`), set in `updates()`; the test literal in `guests_get_no_row_and_count_as_1200` gains `drawn: false` (the only other construction). `record_result` adds it (`matches_drawn = matches_drawn + $4`). The server never computes losses; the client does (D10). The SQL is checked by hand (M8): no Postgres in CI. |
| D4 (Q4) | **`GET /api/me`**, `Authorization: Bearer`, route in a new `server/src/gateway/me.rs`. 200 `{"username", "member_since", "rating", "matches_played", "matches_won", "matches_drawn"}` (`member_since` = `accounts.created_at`, RFC 3339 UTC). Checks in order: account store or session store missing → 503 `{"error":"profile is unavailable"}`; missing/unknown token → 401 `{"error":"not logged in"}`; `profile` answers `None` (no such account) → 401 (same body); `profile` fails → 503 (same body). |
| D5 | **The read.** `AccountStore::profile(id) -> Result<Option<Profile>, ProfileUnavailable>`; `None` means only "no such account". Pg: `SELECT a.username, a.created_at, COALESCE(p.matches_played, 0), COALESCE(p.matches_won, 0), COALESCE(p.matches_drawn, 0), COALESCE(p.rating, 1200) FROM accounts a LEFT JOIN progress p ON p.account_id = a.id WHERE a.id = $1`: a missing progress row reads as fresh progress, never as a logged-out player. Test doubles: `MemoryAccountStore` stores per account its `created_at` (taken at `create`) and a `Profile`, plus a test-only `set_progress(username, played, won, drawn, rating)`; a new test-only `FailingAccountStore` answers every call with its `Unavailable` error. `Profile` is mirrored by hand in `client/src/net/profile.ts` (`Profile`, `parseProfile`) and added to the CLAUDE.md/AGENTS.md mirror rule. |
| D6 (Q4) | **Fresh on every Home.** `Menu.showMenu`, when logged in, calls a new handler `onHomeShown()` after showing Home; every path to Home goes through `showMenu` (page load, after login, Main menu after a match, Cancel in matchmaking, Connection lost, the bar's Home, and the Back buttons of How to play, Settings and History, which now call `showMenu` instead of `showOnly(this.menu)`). `onHomeShown` fetches `GET /api/me` and `GET /api/me/matches?limit=5` in parallel. While loading, Home shows the cached rating and "N matches played", the record and win rate as "—", and "Loading…" in the recent list (the cache has no draws, so it never shows a record that miscounts them). |
| D7 | **Fresh on every Profile.** Opening Profile fetches `GET /api/me` and `GET /api/me/matches?limit=50` in parallel; while loading it shows the cached username and rating, "—" for the rest, and "Loading…" in its status line. |
| D8 (Q8) | **Guest nudge:** one line above the guest login form, "Log in to keep your rating and match history", hidden when logged in. |
| D9 (Q6) | **Home's recent matches:** the last 5, same row builder and look as History (`historyRow`, `historyItem`), with a "See all" button opening History. Empty → "No matches yet". |
| D10 (Q7) | **Numbers:** win rate = `Math.round(100 · won / played)` + `%` (so 1/8 = 12.5 → `13%`); "—" when played is 0. Record text `12 W · 5 L · 2 D`, losses = `max(0, played − won − drawn)`. Member since `Nov 2026` from the UTC month/year of `member_since` with the fixed month names of `text.ts`. |
| D11 | **Late answers, two per open.** Home and Profile each keep one counter; one open = one seq, shared by its two requests (`{seq, token}`). Each answer is judged on its own by `historyAction` (history-screen D10), whose `historyVisible` input is renamed `visible` (the asking page still shows): `render` draws only that half (profile → stats; matches → recent list or graph); `logout-and-menu` / `logout` as for History, so a 401 from either half logs out; `ignore` drops it. The other half may still render; a failed half shows its own error text in its own place (Home: a note under the stats, or the recent list's status; Profile: the status line), while the other half renders normally. A fresh profile also refreshes the cached summary (`setAuth` with username, played, won, rating). |
| D12 (Q5) | **Rating graph** on the Profile page. `ratingPoints(entries)` (newest-first input, not mutated) → oldest-first ratings: entries with a null rating are skipped (the server writes both ratings or neither, match-history D3); the oldest kept entry gives its `rating_before` then its `rating_after`, every later one its `rating_after` (up to 51 points). Fewer than 2 points → the note "Play a match to see your rating over time" instead of the graph. `graphLine(points, width, height, pad)` → `[x, y]` per point: x evenly spaced from `pad` to `width − pad`; y from `pad` (highest) to `height − pad` (lowest); all equal → every y at the vertical centre `height / 2`. Drawn as inline SVG `viewBox 0 0 300 120`, pad 8, polyline stroked `var(--accent)`; the highest rating is labelled at the top-left, the lowest at the bottom-left (one label when equal). Pure maths in `client/src/ui/graph.ts`. |
| D13 | **Home layout (logged in):** the existing `#menu` screen: title, a stats block (big rating, record, win rate, note line), the big Play button, the recent list with "See all". Its How to play, Settings, History and Log out buttons are hidden when logged in (the bar has them); guests still see How to play and Settings there. |
| D14 | **Profile page** (`#profile`, new screen): username, "Member since …", rating, record, win rate, the graph (or its note), a status line. Opened from the bar; no Back button. |
| D15 | **Text only via `textContent`** (usernames are user-supplied); the SVG is built with `createElementNS`, numbers only. |
| D16 | **`welcome` no longer refreshes the cache.** Its `account` is the session's summary from login time (accounts D10), older than what `GET /api/me` returns, so `main.ts` stops calling `setAuth` with it; login, signup and `GET /api/me` are the only writers of the cached summary. Its expired-token handling stays. |
| D17 | **Docs:** CLAUDE.md + AGENTS.md (identical): current-code line mentions the hub and `GET /api/me`; mirror rule gains `Profile` ↔ `client/src/net/profile.ts`. |

## Expected behaviours (tests)

Server:

- S1 (`progress` tests): a draw gives both accounts `drawn: true, won: false`; a win gives `drawn: false` to both.
- S2 (`gateway/me.rs` tests, memory stores): a logged-in account with progress set (played 19, won 12, drawn 2, rating 1250) → 200 with exactly the documented JSON; `member_since` is RFC 3339.
- S3: no token, an unknown token, `Basic …` → 401 `{"error":"not logged in"}`; a valid token whose account the store does not have → 401.
- S4: no account store, no session store, `FailingAccountStore` → 503 `{"error":"profile is unavailable"}`; no store and no token → 503 (stores first).

Client (Vitest, node):

- P1 (`net/profile.test.ts`): `parseProfile` accepts the documented shape; rejects a missing or mistyped field, an unparsable `member_since`, a negative or non-integer count. `fetchProfile` maps a rejected fetch → "Can't reach the server", 401 → expired, 503 → "Your profile is unavailable", other non-ok or a malformed 200 → "Something went wrong" (as `fetchHistory`).
- P2 (`text.test.ts`): `recordText` → `12 W · 5 L · 2 D`, losses never below 0; `winRateText` → `63%` for 12/19, `13%` for 1/8, `—` for 0 played, `100%`, `0%`; `memberSinceText("2026-11-21T10:00:00Z")` → `Nov 2026`, `2026-12-31T23:30:00Z` → `Dec 2026` (UTC, whatever the local zone).
- P3 (`graph.test.ts`): `ratingPoints` over newest-first entries → oldest-first ratings; null-rated entries skipped; no rated entry → `[]`; one → `[before, after]`; the input array is unchanged.
- P4: `graphLine([1200, 1216, 1199], 300, 120, 8)` → x 8, 150, 292; 1216 at y 8, 1199 at y 112; equal ratings → y 60 for all.
- P5 (`history.test.ts`): the renamed `visible` input keeps every existing `historyAction` case.
- P6 (`hub.test.ts`): `hubBar` → visible with `current` for each hub page when logged in; hidden (`current: null`) for every hub page as a guest and for `matchmaking`, `splash`, `rejoining` and no screen when logged in.

Manual (browser, by the user: this machine has no browser automation):

- M1: guest sees the old menu plus the nudge line; can play as before; no hub bar.
- M2: log in → hub bar + Home: rating and matches played at once, then fresh record and win rate, up to 5 recent matches; See all → History.
- M3: bar on Home, Profile, History, How to play, Settings with the current page marked; hidden on matchmaking and in the game; Play from any hub page queues.
- M4: Profile shows member since, record and a rating graph after ≥ 1 match; a new account shows the note.
- M5: after a match, Main menu → Home shows the new rating without a reload.
- M6: narrow window → the bar wraps, nothing overflows.
- M7: delete the session in Redis, open Home → guest menu with "Login expired — play as guest".
- M8 (server, curl + psql): after a draw between two accounts, `GET /api/me` shows `matches_drawn: 1` for both.

## Affected files

- Server: `migrations/0005_progress_drawn.sql`; `services/progress.rs` (`Update.drawn`, SQL); `services/accounts.rs` (`Profile`, `ProfileUnavailable`, `AccountStore::profile`, Pg, memory store fields + `set_progress`, `FailingAccountStore`); `gateway/me.rs` (new), `gateway/mod.rs` (merge routes).
- Client: `net/profile.ts` (new) + test; `net/history.ts` (`visible`) + test; `ui/hub.ts` (new) + test; `ui/graph.ts` (new) + test; `ui/text.ts` + test; `ui/menu.ts`; `index.html`; `main.ts`.
- `GLOSSARY.md` (done), `CLAUDE.md` + `AGENTS.md`.

## Slices

1. Server: draws counted (S1) + migration.
2. Server: `AccountStore::profile` + `GET /api/me` (S2–S4).
3. Client: `net/profile.ts` (P1) + `historyAction` `visible` rename (P5).
4. Client pure: text helpers (P2), graph maths (P3, P4), `hubBar` (P6).
5a. DOM: hub bar, page switching, `onHomeShown` hook, Back buttons through `showMenu`, nudge (no fetching yet). Build; M1, M3, M6.
5b. Home stats + recent list wired to the fetch flow (D6, D9, D11), `welcome` stops refreshing the cache (D16). Build; M2, M5, M7.
5c. Profile page + graph (D7, D12, D14). Build; M4.
5d. Docs (D17); M8.
