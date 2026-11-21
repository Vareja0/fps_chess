-- Match history (#31, plan match-history): one row per finished match with at
-- least one account in it, written in the same transaction as progress. Names
-- are snapshots (a guest has no other record); ratings are NULL for a guest.

CREATE TABLE matches (
    id                  UUID PRIMARY KEY,
    white_account       UUID REFERENCES accounts(id) ON DELETE SET NULL,
    black_account       UUID REFERENCES accounts(id) ON DELETE SET NULL,
    white_name          TEXT NOT NULL,
    black_name          TEXT NOT NULL,
    white_rating_before INTEGER,
    white_rating_after  INTEGER,
    black_rating_before INTEGER,
    black_rating_after  INTEGER,
    -- NULL = draw.
    winner              TEXT CHECK (winner IN ('white', 'black')),
    reason              TEXT NOT NULL,
    started_at          TIMESTAMPTZ NOT NULL,
    finished_at         TIMESTAMPTZ NOT NULL
);

CREATE INDEX matches_white ON matches (white_account, finished_at DESC);
CREATE INDEX matches_black ON matches (black_account, finished_at DESC);
