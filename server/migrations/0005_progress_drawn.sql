-- Draws in progress (#40, plan player-hub D3): losses are played - won -
-- drawn. Draws played before this migration stay counted as losses.

ALTER TABLE progress ADD COLUMN matches_drawn INTEGER NOT NULL DEFAULT 0;
