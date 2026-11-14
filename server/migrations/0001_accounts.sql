-- Accounts and per-account progress. Apply with `sqlx migrate run --source server/migrations`.

CREATE TABLE accounts (
    id           UUID PRIMARY KEY,
    username     TEXT NOT NULL UNIQUE,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE progress (
    account_id   UUID PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
    matches_played INTEGER NOT NULL DEFAULT 0,
    matches_won    INTEGER NOT NULL DEFAULT 0,
    rating         INTEGER NOT NULL DEFAULT 1200
);
