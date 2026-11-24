# ADR-0009: Accounts with password login and Redis sessions

Status: accepted (2026-11-16, #13)

Every player is a guest today: `auth::guest` sanitises a free-text name and nothing
persists. To keep a rating and (later) match history, players need accounts
(#13). We add username + password accounts in PostgreSQL, sessions in Redis, and
carry a session token on the WebSocket `join`. Guests keep playing unchanged in
the same queue.

## Considered options

- **OAuth only** (GitHub/Google/Steam): no password handling, but needs provider
  setup, app registration and account-linking decisions before the first account
  can exist. Chosen instead: username + password first (one argon2id hash per
  account, no external moving parts); OAuth can be added later as an additional
  login method on the same `accounts` table.
- **Auth over the WebSocket protocol** (new `signup`/`login` client messages):
  keeps the single transport, but auth is request/response and fits HTTP better
  (status codes, no surgery on the session state machine whose first message must
  stay `join`/`rejoin`). Chosen: REST endpoints `POST /api/auth/{signup,login,logout}`
  return a token; the existing WS `join` gains an optional `token` field.
- **JWT / signed tokens**: stateless, but there is no server-side revocation and
  the Redis deployment already exists for sessions/pub-sub (architecture README).
  Chosen: opaque random tokens (`session:{token}` → account, 30-day sliding TTL),
  revocable by deletion, verifiable with one `GET`.
- **Separate queues for guests and accounts**: protects rating from smurfing but
  splits a two-player population that cannot afford the split. Chosen: one queue;
  only logged-in players persist progress.
- **Editing migration `0001_accounts.sql` in place** to add the password column:
  it was committed yesterday and only ever applied to throwaway dev databases,
  but the convention holds regardless. Chosen: new `0002` migration; migrations
  are now applied automatically at startup (`sqlx::migrate!`) whenever
  `DATABASE_URL` is set, replacing the manual `sqlx migrate run` step.

## Consequences

- The client makes its first HTTP calls (signup/login/logout) and stores the
  session token in `localStorage`; the menu gains a minimal login UI.
- An invalid or expired token rejects the `join` with `auth_failed` instead of
  silently downgrading to guest — the client clears the token and the player
  re-joins as guest.
- A session caches the account's progress summary at login; the menu shows
  as-of-login stats (rating shown refreshes on the next login).
- Match end is the only writer of progress: both seats' `matches_played`,
  winner's `matches_won`, and an Elo update (K=32, guests count as 1200). A
  storage failure is logged, never fails the match. The Elo was a placeholder,
  replaced by Glicko-2 in ADR-0012 (#30); match history is out of scope (#31).
- When `DATABASE_URL`/`REDIS_URL` are unset the game still runs fully as guests;
  signup/login return 503.
