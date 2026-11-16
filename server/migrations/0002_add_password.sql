-- Password login for accounts. Applied automatically at startup; apply
-- manually with `sqlx migrate run --source server/migrations` only if you
-- must. Adding a NOT NULL column without a default fails on a non-empty
-- table: fine for the throwaway dev databases this has ever run against;
-- never run it against populated data without a backfill.

ALTER TABLE accounts ADD COLUMN password_hash TEXT NOT NULL;

-- Case-insensitive username uniqueness: 0001's plain column UNIQUE would
-- let "Neo" and "neo" coexist; uniqueness is on lower(username) instead.
ALTER TABLE accounts DROP CONSTRAINT accounts_username_key;
CREATE UNIQUE INDEX accounts_username_lower ON accounts (lower(username));
