# Plan: leaderboard

Issue: #62. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Leaderboard**, **Rank**, **Rating**, **Provisional rating**,
**Rating deviation**, **Win rate**, **Account**, **Header**), [ADR-0012](../adr/0012-glicko-2-ratings.md)
(provisional judged at read time, inactivity aging), [plan player-hub](player-hub.md) (hub pages, seq rule),
[plan history-screen](history-screen.md) (`limit` rules). No ADR: a read-only page.

## Goal

Anyone can see the top accounts by rating; a logged-in player also sees where they stand.

## Out of scope

- Per-time-control tables (#43 adds category tabs later; Q1).
- Server-side caching, pagination beyond `limit`, search, profiles of other players.

## Decisions

| # | Decision |
|---|---|
| D1 (Q1) | **One table** on today's single rating; #43 may split it. |
| D2 (Q2) | **Listed:** accounts whose rating is not provisional *now* (`progress::provisional_now`: deviation after inactivity aging ≤ 110). Guests never. An account with 0 matches is never listed because a fresh deviation is 350 (a consequence, not a separate rule). No separate inactivity cutoff. Expected on first deploy: migration 0007 set every existing account's deviation to at least 150, so the board starts empty (`No ranked players yet`) and fills as accounts play; the manual check plays or seeds an established account. |
| D3 (Q3) | **Order:** rating descending, then matches played descending, then username ascending by `to_lowercase` (usernames are unique case-insensitively, so this is total). **Rank:** standard competition: equal ratings share a rank, the next skips (ratings 1500, 1400, 1400, 1300 → ranks 1, 2, 2, 4). The rating shown and sorted is the stored integer, never aged (aging widens only the deviation, ADR-0012). |
| D4 (Q4) | **Row:** rank, username, rating, matches played, **Win rate** (whole %, `winRateText`, client-side from played and won). No record, no provisional mark. The rank shows as `#1` (display only). A ranked account has played ≥ 1, so its win rate is never `—`. |
| D5 (Q5) | **Endpoint** `GET /api/leaderboard?limit=N`, public. `limit` parsed like match history's, with the leaderboard's own numbers: absent → 50; a whole number ≥ 1 (leading `+`/zeros accepted) clamped to 100, a number too big for `i64` → 100; anything else → 400 `{"error":"limit must be a whole number from 1"}`. (A raw `+` in a query string decodes to a space, so `?limit=+2` is a 400 and `?limit=%2B2` is 2, as in history.) The number rule moves out of `gateway/history.rs` into a shared `gateway::parse_limit(text: Option<&str>, default: i64, max: i64) -> Option<i64>` (`None` = bad) taking the already-decoded value; each route keeps its own `Result<Query<_>, QueryRejection>` (a rejection → 400) and its own error reply. History keeps 20 / 50; its tests stay green. The limit numbers are server-only: the client never sends `limit`. No account store → 503 `{"error":"leaderboard is unavailable"}`; a failed read → 503, same body. 200 body: `{"entries":[{"rank","username","rating","matches_played","matches_won"}…], "you": …}`; entries in D3 order, at most `limit`. `you`: the route calls `standings()` **once** and builds both `entries` and `you` from that one ranking. With a Bearer token naming an account that is in the ranking → its row from the ranking; naming an account not in it → `profile(id)`: `Some` → the row with `rank: null`, `None` (account gone) → `you: null`, a failed `profile` read → `you: null` (the page is still useful; status 200). Shape: `{"rank": n \| null, "username", "rating", "matches_played", "matches_won"}` (`rank` null when provisional; else the account's rank in the full ranking, even outside `limit`); no token, an unknown token, no session store, or a token whose account is gone → `null` (never 401: the route is public). The win rate is computed by the client from played and won (D4), so the JSON carries `matches_won`, not a percentage. |
| D6 (Q6) | **Page:** a **Leaderboard** item in the Header for everyone. Accounts: Play, Profile, History, Leaderboard, How to play, Settings. Guests: Play, Leaderboard, How to play, Settings. The page lists `entries` (the server's default 50; no client constant); the player's own row is highlighted (exact string equality of `you.username` and the entry's username: the server returns the stored casing for both); if `you` has a rank and is not among `entries`, a `…` separator and the own row follow the list; if `you.rank` is null, a line: `Your rating is provisional (?): play more matches to be ranked.` Empty `entries` → `No ranked players yet`; both lines may show together (the empty line above the provisional one). **Login changes while the page shows:** the leaderboard counts as an account page for a lost login: `expired()`'s `accountPage` test gains `screen === "leaderboard"`, so an expiry, a log-out-everywhere or a deletion answer landing there goes to the guest menu with its note, as on Home, Profile and History (and its answer, carrying the old token, is dropped by the token rule). A login cannot start here (the login card is on the Play page; the Header's Log in goes there), and the Header's Log out goes to the Play page, both as today. Accepted: reading `you` refreshes the caller's session TTL (`account_for_token`), as every token route does. Accepted: a player whose session expired elsewhere and who opens the leaderboard sees it as a guest (`you: null`; the server never answers 401 here); the next account page logs them out. Loading `Loading…`, errors as hub pages: `Leaderboard is unavailable` (503), `Can't reach the server`, `Something went wrong`. |
| D7 (Q7) | **Freshness:** fetched on each opening of the page (`limit` not sent: the server's 50); late answers dropped by the flow's seq rule; no server cache. **Query:** `SELECT a.id, a.username, p.rating, p.matches_played, p.matches_won, p.rating_deviation, p.volatility, p.last_rated_at FROM accounts a JOIN progress p ON p.account_id = a.id WHERE p.rating_deviation <= 110` (aging only raises the deviation, so this is a superset), then `provisional_now` in Rust, then D3. The `110` is bound from `rating::PROVISIONAL_ABOVE` (made `pub`), never written in the SQL. A deliberate O(n) scan of established accounts on every page open; if it ever matters, cache or materialise the ranking. |
| D8 (Q8) | **Glossary:** **Leaderboard**, **Rank** (done). |
| D9 | **Server shape.** Pure `services/leaderboard.rs`: `Standing { account_id, username, rating, matches_played, matches_won, stored: Stored }`, `Ranked { rank: u32, account_id, username, rating, matches_played, matches_won }`, `pub fn rank(standings: Vec<Standing>, now) -> Vec<Ranked>` (drops provisional, sorts D3, assigns ranks). Store seam: `AccountStore::standings() -> Result<Vec<Standing>, ProfileUnavailable>` (Pg: D7's query; memory: from its profiles: `Stored { rating: profile.rating, deviation: 50 when not provisional else 350, volatility: rating::FRESH.volatility, last_rated_at: None }` (so aging is tested only in the pure `rank`, R3; the Pg `last_rated_at` path is checked by hand); `FailingAccountStore`: error). **Route order:** account store missing → 503; `standings()` (fail → 503); then the token (session store, `account_for_token`); `profile(id)` only when the caller is not in the ranking. `you` for a ranked account comes from the ranking; for a provisional one from `profile(id)` with `rank: null`. Route in new `gateway/leaderboard.rs`. |
| D10 | **Client shape.** `client/src/net/leaderboard.ts`: `LeaderboardEntry`, `Leaderboard {entries, you: (Omit<LeaderboardEntry,"rank"> & {rank: number \| null}) \| null}`, strict `parseLeaderboard` (rank a positive integer, or null only in `you`; counts non-negative integers; rating an integer; one bad entry → null), `fetchLeaderboard(token \| null, fetchImpl)` (Bearer only with a token; never throws; result `{ok:true, board} \| {ok:false, error}`, no `expired`: a 401 never comes). Mirror rule in CLAUDE.md/AGENTS.md: the leaderboard JSON in `gateway/leaderboard.rs` ↔ `client/src/net/leaderboard.ts`. `ClientFlow`: `Screen`, `Page`, `openPage`'s page union and `seq` gain `"leaderboard"`; `openPage("leaderboard")` works for guests too (today `openPage` returns early without a login for every page but How to play and Settings: the leaderboard joins those two in the guest path, then fetches); `FlowView.leaderboard: Half<Leaderboard>`. `FetchRequest` gains the variant `{page:"leaderboard", half:"board", what:"leaderboard", token: string \| null, seq}`. In `answered`, a leaderboard answer is accepted when its token equals the current login's token, or both are null (a guest), and it is current by the usual seq/screen rule; it never logs out (no 401). Pure text in `ui/text.ts`: `leaderboardView(board)` → `{rows: {rank: "#1", name, rating, played, winRate, mine}[], tail: row \| null, empty: string, note: string}` (`empty` = `No ranked players yet` or `""`; `note` = the provisional line or `""`; both constants in `text.ts`). `hub.ts`: `HeaderItem` gains `"leaderboard"`, its `page()` mapping and the two item lists (D6). |

## Expected behaviours (tests)

Server, ranking (`services/leaderboard.rs`):

- R1: 1500/10 played, 1400/5, 1400/9, 1300/3 (all established) → order 1500, 1400 (9 played), 1400 (5 played), 1300; ranks 1, 2, 2, 4.
- R2: equal rating and played → username order, case-insensitive (`alice` before `Bob`).
- R3 (builds `Standing`s directly, volatility 0.06): a deviation 120 account, and one with deviation 100 whose `last_rated_at` is 2 years ago (aged above 110) → both left out; deviation 100 rated yesterday → in.
- R4: empty input → empty.

Server, route (`gateway/leaderboard.rs`, memory stores):

- L1: three established accounts and one provisional (made provisional through the memory store's own `set_deviation`) → 200, `entries` the three in order with ranks and fields, `you: null` without a token.
- L2: `limit`: absent → up to 50 (51 accounts → 50); `?limit=2`, `?limit=+2`, `?limit=002` → 2; `?limit=999` and `?limit=99999999999999999999` → 100 (101 accounts); `?limit=0`, `?limit=x`, `?limit=-1` → 400 with the text. History's existing limit tests stay green after the shared `parse_limit`.
- L3: `you` with a token: an established account outside the limit (`?limit=1`, it is 3rd) → `you.rank` 3; a provisional account → `you.rank: null` with its rating and counts; a ranked caller's `you` has the same rating and counts as its `profile(id)`; an unknown token → `you: null`, status 200; no session store → `you: null`; a token whose account was deleted → `you: null`.
- L4: no account store → 503 `leaderboard is unavailable`; failing store → 503. (A failed `profile` read for `you` alone is not a 503, L3's rule; covered by a test double whose `standings` works and `profile` fails: an unranked caller → `you: null`, 200; a ranked caller → its ranked row, showing `profile` is not called for it.)
- Manual (Postgres): the query on the dev database lists only deviation ≤ 110 accounts, aged ones dropped. Automated: `pg_standings_list_only_established_accounts` (#60).

Client:

- N1 (`net/leaderboard.test.ts`): a good body parses, with `you: null` and with a `you` of `rank: null`; bad rank (0, 1.5, null in entries), negative counts, non-integer rating, missing `you` key, bad `you` → null. `fetchLeaderboard(null)` sends no authorization header; with a token it sends `Bearer`; 503 → `Leaderboard is unavailable`; 500 → `Something went wrong`; malformed → `Something went wrong`; network → `Can't reach the server`; any 4xx → `Something went wrong`.
- T1 (`ui/text.test.ts`): rows formatted (`#1`, win rate via `winRateText`), `mine` on the row whose username equals `you.username`; `you` ranked outside → `tail` is its row (`mine`); `you` inside → `tail` null; `you` provisional → `note` the provisional line, tail null; no entries → `empty` `No ranked players yet`; no entries and `you` provisional → both; guest (`you` null) → no mine, no tail, both lines empty; a row with 10 played, 3 won (4 drawn) → `30%` (draws count as played, not won).
- H1 (`ui/hub.test.ts`): Header items for accounts and guests in the D6 order; Leaderboard current on its page.
- F1 (`clientFlow.test.ts`): `openPage leaderboard` as a guest → screen `leaderboard`, fetch with `token: null`; as an account → with its token; answer → `leaderboard` ok; error → error text; a late answer after reopening → dropped; leaving the page then answering → dropped; a guest's answer (token null) accepted; an answer with a token after the player logged out → dropped; a guest's null-token answer arriving after a login → dropped. Slice 6a changes `answered`'s opening guard (`!this.auth || request.token !== this.auth.token`) to compare tokens with null for a guest.
- F2: on the leaderboard page as an account, an expired answer from another page's late fetch, an ok log-out-everywhere answer and an ok delete answer → each: logged out, guest menu with its note (`Login expired — play as guest`, `Logged out everywhere`, `Account deleted`). `openPage leaderboard` while queued or in a match → ignored.

Manual: the page as a guest and logged in (own row highlighted / below the list / provisional line), mobile width.

## Affected files and interfaces

- `server/src/services/leaderboard.rs` (new), `services/mod.rs`, `services/accounts.rs` (`standings`), `gateway/leaderboard.rs` (new), `gateway/mod.rs`.
- `server/src/gateway/mod.rs`: `parse_limit` (moved from `gateway/history.rs`).
- `client/src/net/leaderboard.ts` (+ test), `client/src/game/clientFlow.ts` (+ test), `client/src/ui/text.ts` (+ test), `client/src/ui/hub.ts` (+ test), `client/src/ui/menu.ts`, `client/src/main.ts` (adapter), `client/index.html` (Header item, section, CSS with theme variables).
- `GLOSSARY.md` (done), `CLAUDE.md` + `AGENTS.md` (identical: current-code line, mirror rule), `docs/architecture/README.md` (the route).

## Slices

1. Ranking (R1–R4).
2a. `AccountStore::standings` (memory, failing, Pg); manual Pg query.
2b. Shared `parse_limit` extracted, no behaviour change (history tests green).
2c. The route (L1–L4).
3. Client net (N1) + the mirror rule in CLAUDE.md/AGENTS.md (identical).
4. Text (T1).
5. Header items (H1; `HeaderItem`'s mapping targets the flow's `Page`, so the flow's `Screen`/`Page` unions gain `"leaderboard"` in this slice).
6a. Flow page + fetch (F1).
6b. Lost login on the page (F2).
7a. Adapter (`main.ts`) and `menu.ts` with the page markup.
7b. CSS (theme variables; `uiTheme.test.ts`), mobile width, build, manual.
8. Docs (current-code line, architecture README).
