-- Glicko-2 ratings (plan glicko-ratings D2, D4, D5; ADR-0012). `rating` stays
-- an integer; existing accounts keep it, with a deviation from games played
-- (350 at none, falling to 150 at 30 or more). Float arithmetic on purpose:
-- integer division would truncate.
ALTER TABLE progress
    ADD COLUMN rating_deviation DOUBLE PRECISION NOT NULL DEFAULT 350,
    ADD COLUMN volatility       DOUBLE PRECISION NOT NULL DEFAULT 0.06,
    ADD COLUMN last_rated_at    TIMESTAMPTZ NULL;

UPDATE progress
SET rating_deviation = GREATEST(150.0, 350.0 - matches_played * 200.0 / 30.0);
