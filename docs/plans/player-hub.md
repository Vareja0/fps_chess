# Plan: player hub — Home, Profile, History behind a hub bar; `GET /api/me`

Issue: #40. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Player hub**, **Hub bar**, **Home**, **Profile page**,
**Rating graph**, **Record**, **Win rate**, **Progress**, **Rating**, **Match history**, **History screen**, **Menu**,
**Account**, **Guest**, **Session token**), [plan history-screen](history-screen.md) (late-answer guard D5/D10, row
format D3, deterministic dates D12, textContent only D11), [plan match-history](match-history.md) (D5 `limit`, at
most `MAX_LIMIT` = 50; D6 error order; D16 caller from the token), [plan accounts](accounts.md) (D10 cached
summary, changed here by D16), `docs/plans/cartoon-look.md`. No new ADR: screens and a read endpoint are cheap to
change.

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
- Back-filling draws played before this change: they stay counted as losses, so an old account's **Record** can
  disagree with draw badges in its History (accepted, dev data).
- Automated tests of DOM code (`menu.ts`, `main.ts`, `index.html`): checked by hand (M1–M9), as for #38.
- The game-over duel tally helper `recordText` (`text.ts`, "Duels: 2 won · 1 lost"): untouched.

## Decisions

| # | Decision |
|---|---|
| D1 (Q1) | **Hub for accounts only.** Logged in: hub bar + Home + Profile + History (the #38 screen) + How to play + Settings. Guests: today's menu, unchanged except D8. |
| D2 (Q2) | **Hub bar** (`#hub-bar`, a separate element, not a `.screen`), fixed at the top of the page with `z-index: 11` (screens are 10). While it shows, `body` gets class `hub`; `Menu` keeps a CSS variable `--hub-h` equal to the bar's current height with a `ResizeObserver` on `#hub-bar` (the height changes when it wraps), and `body.hub .screen { padding-top: var(--hub-h); overflow-y: auto; align-items: start }` with the panel centred by `margin: auto`, so the bar never covers a page and a page taller than what is left scrolls from its top. `--hub-h` is written whenever the bar becomes visible and on every resize (a hidden bar measures 0, so it is not read then). The bar's buttons get their own CSS (they are outside `.screen`). Buttons in order: **Play** (accent), Home, Profile, History, How to play, Settings, Log out; each page button carries `data-page` = its screen id (`menu` for Home). It wraps onto two lines on a narrow window (`flex-wrap`), no hamburger. Visibility comes from a pure rule `hubBar(screen: string \| null, loggedIn: boolean) -> {visible: boolean, current: string \| null}` in `client/src/ui/hub.ts`: visible exactly when logged in and `screen` is one of the hub pages `menu`, `profile`, `history`, `howto`, `settings`; `current` = that screen id, `null` when hidden. `Menu` applies it in `showOnly` (with `screen?.id ?? null`) **and** in `setAccount` (for the screen showing now), setting `aria-current="page"` on the current page's button. Matchmaking, splash, rejoining and the game therefore hide it. The bar's Play and Home's Play both call `onPlay("")`, and `main.ts` no longer stores an empty name over the saved guest name (it stores only a guest's name); the bar is hidden while queued, so it cannot queue twice. |
| D3 (Q3) | **Draws counted.** Migration `0005_progress_drawn.sql`: `ALTER TABLE progress ADD COLUMN matches_drawn INTEGER NOT NULL DEFAULT 0`. `progress::Update` gains `drawn: bool` (`score == 0.5`), set in `updates()`; every other `Update` literal (found by grep; today one, in a test) gains `drawn: false`. `record_result`'s update becomes `… matches_won = matches_won + $2, matches_drawn = matches_drawn + $4, rating = $3 …` with `$4 = i32::from(u.drawn)`. The server never computes losses; the client does (D10). The existing missing-row handling (`written.rows_affected() == 0` logs) is unchanged. The SQL is checked by hand (M8): no Postgres in CI. |
| D4 (Q4) | **`GET /api/me`**, `Authorization: Bearer`, in a new `server/src/gateway/me.rs` with its own small store/token check (not shared with `gateway/history.rs`, so the two error bodies stay independent). 200 `{"username", "member_since", "rating", "matches_played", "matches_won", "matches_drawn"}` (`member_since` = `accounts.created_at`, RFC 3339 UTC). Checks in order: account store or session store missing → 503 `{"error":"profile is unavailable"}`; missing/unknown token → 401 `{"error":"not logged in"}`; `profile` answers `None` → 401 (same body); `profile` fails → 503 (same body). |
| D5 | **The read.** `AccountStore::profile(id) -> Result<Option<AccountProfile>, ProfileUnavailable>`; `None` means only "no such account". Pg: `SELECT a.username, a.created_at, COALESCE(p.matches_played, 0), COALESCE(p.matches_won, 0), COALESCE(p.matches_drawn, 0), COALESCE(p.rating, 1200) FROM accounts a LEFT JOIN progress p ON p.account_id = a.id WHERE a.id = $1`: a missing progress row reads as fresh progress. Test doubles: `MemoryAccountStore` keeps, per lowercased username, the account, its hash and a `Profile` (with `created_at` taken at `create`); `verify_login` derives its `AccountSummary` from that `Profile`, so both stay in step; a test-only `set_progress(username, played, won, drawn, rating)` updates the `Profile`; `profile(id)` scans by id. A test-only `FailingAccountStore` answers `create`, `verify_login` and `profile` with their `Unavailable` errors. `Profile` is mirrored by hand in `client/src/net/profile.ts` (`Profile`, `parseProfile`) and added to the CLAUDE.md/AGENTS.md mirror rule. |
| D6 (Q4) | **Fresh on every Home.** `Menu.showMenu`, when logged in, calls a new handler `onHomeShown()` after showing Home. Every path to Home goes through `showMenu`: page load, **login/signup success** (`main.ts` now calls `showMenu` after `setAuth`), Main menu after a match, Cancel in matchmaking, Connection lost, the bar's Home, and the Back buttons of How to play, Settings and History (now `showMenu`, not `showOnly(this.menu)`). **Log out** (bar or late 401) calls `setAuth(null)` then `showMenu` (the guest menu, no fetch). `setAccount` never fetches and writes no stats: it only switches guest/hub layout and re-applies `hubBar`, so the cache refresh in D11 cannot loop or overwrite fresh numbers. The stats block is written by `showMenu` (from the cache: loading state) and by a rendered profile (fresh). `Home` and `Profile` increment their counter on every open, also a re-open of the same page from the bar. Boot order: `main.ts` reads `auth` only inside handlers, never while `new Menu` runs; `setAccount` at boot runs with no screen showing, so the bar stays hidden (`hubBar(null, …)`) until the first `showMenu` (also the delayed one after a failed Rejoining, which then fetches — intended). `onHomeShown` fetches `GET /api/me` and `GET /api/me/matches?limit=5` in parallel. While loading, Home shows the cached username, rating and `playedText(n)` ("1 match played" / "N matches played"), the record and win rate as "—", and "Loading…" in the recent list (the cache has no draws). The progress write is spawned at match end and is not awaited before `match_ended` (accounts D13), so a Home opened right after a match may show the previous rating; accepted: the next Home open shows the new one, and no error is shown for it. |
| D7 | **Fresh on every Profile.** Opening Profile fetches `GET /api/me` and `GET /api/me/matches?limit=50` in parallel; while loading it shows the cached username and rating, "—" for the rest, and "Loading…" in its status line. The History screen keeps fetching without `limit` (the server's default 20). |
| D8 (Q8) | **Guest nudge:** one line (`#menu-nudge`) above the guest login form, "Log in to keep your rating and match history", hidden when logged in. |
| D9 (Q6) | **Home's recent matches:** the last 5, same row builder and look as History (`historyRow`, `historyItem`), with a "See all" button opening History. Empty → "No matches yet". |
| D10 (Q7) | **Numbers:** win rate = `Math.round(100 · won / played)` + `%` (1/8 = 12.5 → `13%`); "—" when played is 0. `accountRecordText` → `12 W · 5 L · 2 D`, losses = `max(0, played − won − drawn)`. Member since `Nov 2026`, formatted with `timeZone: "UTC"` and the fixed month names of `text.ts`. |
| D11 | **Late answers, two per open.** The guard becomes generic: `historyAction` moves to `client/src/net/answer.ts` as `answerAction(result: Answer, request: {seq: number; token: string}, now: {latestSeq: number; token: string \| null; visible: boolean}): AnswerAction`, where `Answer = {ok: true} \| {ok: false; expired: boolean}` (both `HistoryResult` and `ProfileResult` fit). One change in meaning: `render` also needs `now.token === request.token`, so an answer for a login that is gone never renders (it is `ignore`). Per page: see the table below. One open = one seq shared by its requests; each answer is judged on its own: `render` draws only that half; `logout-and-menu` → `setAuth(null)` + guest menu with "Login expired — play as guest"; `logout` → `setAuth(null)`, and if Profile or History is showing, the guest menu; if the player is queued (`inQueue`), the client leaves the queue itself: `inQueue = false`; if the join was already sent (`wantJoin === null`) it sends `leave_queue`, else it clears `wantJoin` so no join is ever sent without the token it was queued under; then the guest menu. Every path where a 401 sends the player to the guest menu shows "Login expired — play as guest"; on How to play or Settings only `setAuth(null)` runs (the bar goes, the page stays, it works for guests). The steps come from a pure `lateLogoutSteps({inQueue, joinSent, screen}) -> {leaveQueue, clearJoin, toGuestMenu}` in `client/src/net/answer.ts`, which `main.ts` executes; `ignore` drops it. Disagreeing halves: a 401 logs out whenever it lands; any answer after that sees a different token and is ignored (401/401: the second is ignored; 200 then 401: renders, then logs out; 401 then 200: logs out, the 200 is ignored). A failed half shows its own error text in its own place while the other half renders normally: Home's profile half in the note line under `#home-stats` (the stats keep the cached loading values), its matches half in `#home-recent`'s status line; Profile's profile half in its status line, its graph half where the graph would be (one place each, so a later success never blanks the other half's error). A `logout` for a superseded Home while Home shows takes the guest menu path with the expiry note (`lateLogoutSteps`, P7). A fresh profile that renders also refreshes the cached summary (`setAuth` with username, played, won, rating; no fetch, D6). |
| D12 (Q5) | **Rating graph** on the Profile page. `ratingPoints(entries)` (newest-first input, not mutated) → oldest-first ratings: entries with a null rating are skipped (the server writes both ratings or neither, match-history D3); the oldest kept entry gives its `rating_before` then its `rating_after`, every later one its `rating_after` (up to 51 points). Fewer than 2 points → the note "Play a match to see your rating over time" instead of the graph. `graphLine(points, width, height, pad)` → `[x, y]` per point: x evenly spaced from `pad` to `width − pad`; y from `pad` (highest) to `height − pad` (lowest); all equal → every y at the vertical centre `height / 2`. Drawn as inline SVG (labels via `textContent`, numbers only) `viewBox 0 0 300 120`, pad 8, polyline stroked `var(--accent)`; the line is drawn in the width minus a 36 px right gutter, where the highest rating is labelled at the top and the lowest at the bottom (`text-anchor: end`, x = width − pad; one label when equal), clear of the line at both ends. Pure maths in `client/src/ui/graph.ts`. |
| D13 | **Home layout (logged in):** the existing `#menu` screen: title; the stats block `#home-stats` (username, big rating, record, win rate, a note line for errors), which replaces the old `#menu-account` line (removed); the big Play button; the recent list `#home-recent` with "See all". `#menu-howto`, `#menu-settings`, `#menu-history` and `#menu-logout` are hidden when logged in (the bar has them; the `hidden` CSS rule covers every new and toggled id); guests still see How to play and Settings there. |
| D14 | **Profile page** (`#profile`, new screen): username, "Member since …", rating, record, win rate, the graph (or its note), a status line. Opened from the bar; no Back button. |
| D15 | **Text only via `textContent`** (usernames are user-supplied); the SVG is built with `createElementNS`, numbers only. |
| D16 | **`welcome` no longer refreshes the cache.** Its `account` is the session's summary from login time (accounts D10), older than what `GET /api/me` returns, so `main.ts` stops calling `setAuth` with it; login, signup and a rendered `GET /api/me` are the only writers of the cached summary. Its other reader, the match name (`auth.account.username`), does not change. `auth_failed` handling stays. |
| D19 | **Menu API.** `MenuHandlers` gains `onHomeShown()` and `onProfileOpen()`; the bar's Play → `onPlay("")`, Home → `showMenu`, Profile → `onProfileOpen`, History → `onHistoryOpen`, How to play / Settings → the existing screens, Log out → `onLogout`. "See all" on Home → `onHistoryOpen` (a second way to History, intentional). `Menu.screens` gains `profile`. New `Menu` methods: `showHomeStats(stats)` / `showHomeStatsError(text)`, `showHomeRecent(rows)` / `showHomeRecentError(text)`, `showProfileLoading(cached)`, `showProfile(fields)`, `showProfileGraph(points)` / `showProfileError(text)`, `visible(screenId)`. |
| D20 | **The hub is the first thing seen** (asked after review, like a chess site): the menu pages (Home / guest menu, Profile, History, How to play, Settings), matchmaking and the match-found splash are full opaque pages (`.screen.page`), and the scene is not drawn while one shows (`coversGame(screen)` in `client/src/ui/hub.ts`). The board appears only when a match starts. Rejoining, the game-over box and promotion stay overlays on the match. For guests too. |
| D18 | **Naming.** In code, `Profile` (server `AccountProfile`, client `Profile`), `AccountStore::profile` and `fetchProfile` mean the data the **Profile page** shows; the glossary's "avoid: profile" for **Account** is about naming the account itself, and gets that note. |
| D17 | **Docs:** CLAUDE.md + AGENTS.md (identical): current-code line mentions the hub, `GET /api/me` and draws in progress; mirror rule gains `Profile` ↔ `client/src/net/profile.ts`. |

Late answers per page (D11):

| Page | Counter | `visible` | Requests and where each renders |
|---|---|---|---|
| History | `historySeq` | `menu.visible("history")` | matches (no limit) → list |
| Home | `homeSeq` | `menu.visible("menu")` | profile → stats block; matches `limit=5` → recent list |
| Profile | `profileSeq` | `menu.visible("profile")` | profile → profile fields; matches `limit=50` → graph |

`Menu.historyVisible()` becomes `Menu.visible(screenId)`.

## Expected behaviours (tests)

Server:

- S1 (`progress` tests): a draw gives both accounts `drawn: true, won: false`; a win gives the winner `won: true, drawn: false` and the loser `won: false, drawn: false`.
- S2 (`gateway/me.rs` tests, memory stores): an account with progress set (played 19, won 12, drawn 2, rating 1250) → 200 with exactly the documented JSON. `member_since` is `chrono::DateTime<Utc>` through serde (as in match history), so a `created_at` of 2026-11-21 10:00:00 UTC (set by a test-only `set_created_at`) reads `"2026-11-21T10:00:00Z"`.
- S3: no token, an unknown token, `Basic …`, `Bearer ` with an empty token (`bearer` gives `""`, which no session has) → 401 `{"error":"not logged in"}`; a token minted in `MemorySessionStore` for a random account id the account store does not have → 401.
- S4: no account store, no session store, `FailingAccountStore` → 503 `{"error":"profile is unavailable"}`; no store and no token → 503 (stores first).
- S5 (`accounts` tests): `MemoryAccountStore` login after `set_progress` returns the updated summary (the double stays consistent).

Client (Vitest, node):

- P1 (`net/profile.test.ts`), for `fetchProfile(token: string, fetchImpl: typeof fetch = fetch): Promise<ProfileResult>` with `ProfileResult = {ok: true; profile: Profile} | {ok: false; expired: true} | {ok: false; expired: false; error: string}`: `parseProfile` accepts the documented shape; rejects a missing or mistyped field, an unparsable `member_since`, a negative or non-integer count. `fetchProfile` maps a rejected fetch → "Can't reach the server", 401 → expired, 503 → "Your profile is unavailable", other non-ok or a malformed 200 → "Something went wrong"; it sends the Bearer header to `/api/me`.
- P2 (`net/history.test.ts`), for `fetchHistory(token: string, fetchImpl: typeof fetch = fetch, limit?: number)`: `fetchHistory(token, fetchImpl, 5)` requests `/api/me/matches?limit=5`; without a limit, `/api/me/matches`.
- P3 (`net/answer.test.ts`, the former `historyAction` tests moved here with `historyVisible` → `visible`; `history.test.ts` keeps only parsing and fetching): every former `historyAction` case holds for `answerAction` with `visible`; new: a non-expired answer whose request token differs from `now.token` → `ignore`; the 401-then-200 and 401/401 sequences from D11 (second answer ignored); it accepts both a `HistoryResult` and a `ProfileResult` (type check).
- P4 (`text.test.ts`): `accountRecordText` → `12 W · 5 L · 2 D`, losses never below 0; `winRateText` → `63%` for 12/19, `13%` for 1/8, `—` for 0 played, `100%`, `0%`; `memberSinceText("2026-11-21T10:00:00Z")` → `Nov 2026`, `2026-12-31T23:30:00Z` → `Dec 2026` (UTC by construction). `playedText(1)` → `1 match played`, `playedText(19)` → `19 matches played`. The existing `recordText` tests stay as they are; `accountText` and its tests are deleted in slice 5b, together with its one user (`setAccount`'s account line, D13), not here.
- P5 (`graph.test.ts`): `ratingPoints` over newest-first entries → oldest-first ratings; null-rated entries skipped; no rated entry → `[]`; one → `[before, after]`; input unchanged. `graphLine([1200, 1216, 1199], 300, 120, 8)` → x 8, 150, 292; 1216 at y 8, 1199 at y 112; equal ratings → y 60 for all; two points → x 8 and 292; 51 points → first x 8, last x 292, evenly spaced.
- P7 (`net/answer.test.ts`): `lateLogoutSteps` → queued with the join sent: leave queue + guest menu; queued with the join pending: clear the join + guest menu, no leave; not queued on Profile or History: guest menu; on Home: guest menu; on How to play or Settings: nothing more.
- P8 (`hub.test.ts`): `coversGame` → true for `menu`, `profile`, `history`, `howto`, `settings`, `matchmaking`, `splash`; false for `null` (in a match) and `rejoining`.
- P6 (`hub.test.ts`): `hubBar` → `{visible: true, current: id}` for each of `menu`, `profile`, `history`, `howto`, `settings` when logged in (`current` for Home is `"menu"`); `{visible: false, current: null}` for every hub page as a guest, and for `matchmaking`, `splash`, `rejoining` and `null` when logged in.

Manual (browser, by the user: this machine has no browser automation):

- M1: guest sees the old menu plus the nudge line; can play as before; no hub bar.
- M2: log in → hub bar + Home at once: rating and matches played, then fresh record and win rate, up to 5 recent matches; See all → History.
- M3: bar on Home, Profile, History, How to play, Settings, current page marked, page content not covered; hidden on matchmaking and in the game; Play from any hub page queues.
- M4: Profile shows member since, record and a rating graph after ≥ 1 match; a new account shows the note.
- M5: after a match, Main menu → Home shows the new rating without a reload.
- M6: narrow window → the bar wraps, nothing overflows or hides content.
- M7: delete the session in Redis, open Home → guest menu with "Login expired — play as guest".
- M8 (server, curl + psql): after a draw between two accounts, `GET /api/me` shows `matches_drawn: 1` for both.
- M9: log out from Profile (bar) → guest menu, bar hidden.
- M13: page load, as a guest and logged in → only the menu page, no board behind it; Play → matchmaking page → splash → the board appears; Main menu after the match → the page again.
- M10: log in on two tabs; play a match in one; Main menu there, then reload the other → both Homes show the new rating once loaded (the stale `welcome` summary never overwrites it).
- M11: log out from the bar while Home is still loading → when the answers land, the guest menu shows no `#home-stats` and no recent list.
- M12: block `/api/me` (devtools), click Play at once, then delete the session in Redis and let `/api/me` answer 401 → back to the guest menu with "Login expired — play as guest", not queued as a guest.

## Affected files

- Server: `migrations/0005_progress_drawn.sql`; `services/progress.rs`; `services/accounts.rs` (`Profile`, `ProfileUnavailable`, `AccountStore::profile`, Pg, memory store shape + `set_progress`, `FailingAccountStore`); `gateway/me.rs` (new), `gateway/mod.rs`.
- Client: `net/profile.ts` (new) + test; `net/answer.ts` (new, from `history.ts`) + test; `net/history.ts` (`limit`) + test; `ui/hub.ts` (new) + test; `ui/graph.ts` (new) + test; `ui/text.ts` + test; `ui/menu.ts`; `index.html`; `main.ts`.
- `GLOSSARY.md` (done), `CLAUDE.md` + `AGENTS.md`.

## Slices

1. Server: draws counted (S1) + migration.
2. Server: `AccountStore::profile`, memory/failing doubles (S5), `GET /api/me` (S2–S4).
3. Client net: `answerAction` (P3), `fetchHistory` limit (P2), `net/profile.ts` (P1); in the same slice `main.ts`'s `openHistory` switches to `answerAction` and `Menu.historyVisible()` becomes `Menu.visible(screenId)`, so the build stays green.
4. Client pure: text helpers (P4), graph maths (P5), `hubBar` (P6).
5a. `welcome` stops refreshing the cache (D16). Build.
5b. DOM layout: Home's `#home-stats` (filled from the cache, D6 loading state) and empty `#home-recent`, `#menu-account` removed with `accountText` and its tests, the nudge, Back buttons and login/logout through `showMenu`, the `onHomeShown` hook (empty for now), no empty guest name stored (D6 wiring, D8, D13). Build; M1.
5b'. DOM: hub bar without the Profile button, `hubBar` applied in `showOnly` and `setAccount`, `--hub-h` and the padding, and Home's four buttons hidden when logged in (in this slice, so the hub is never without a way to them) (D2, D13). Build; M3 for Home, History, How to play and Settings, M6.
5c. Home stats + recent list wired to the fetch flow (D6, D9, D11). Build; M2, M5, M7, M10.
5d. Profile page fields and its bar button, fetched (D7, D14). Build; M3 for Profile, M9.
5d'. The rating graph SVG (D12). Build; M4.
5e. Docs (D17); M8.
