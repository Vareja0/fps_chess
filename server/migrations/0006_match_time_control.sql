-- Each match's time control (plan time-controls D13). Matches recorded
-- before time controls existed were all played at 10+0.
ALTER TABLE matches ADD COLUMN time_control TEXT NOT NULL DEFAULT '10+0';
