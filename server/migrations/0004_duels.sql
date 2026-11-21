-- Duel records (#39, plan duel-detail): one row per decided duel of a
-- recorded match, written in the same transaction as its `matches` row.
-- Text columns hold the wire names; `seq` 1 is the first decided duel.

CREATE TABLE duels (
    match_id        UUID NOT NULL REFERENCES matches(id) ON DELETE CASCADE,
    seq             SMALLINT NOT NULL,
    from_file       SMALLINT NOT NULL,
    from_rank       SMALLINT NOT NULL,
    to_file         SMALLINT NOT NULL,
    to_rank         SMALLINT NOT NULL,
    -- Piece kind, NULL = no promotion.
    promotion       TEXT,
    arena           TEXT NOT NULL,
    attacker_color  TEXT NOT NULL CHECK (attacker_color IN ('white', 'black')),
    attacker_piece  TEXT NOT NULL,
    defender_piece  TEXT NOT NULL,
    winner          TEXT NOT NULL CHECK (winner IN ('attacker', 'defender')),
    reason          TEXT NOT NULL,
    duration_ms     INTEGER NOT NULL,
    attacker_health INTEGER NOT NULL,
    defender_health INTEGER NOT NULL,
    attacker_shots  INTEGER NOT NULL,
    defender_shots  INTEGER NOT NULL,
    attacker_hits   INTEGER NOT NULL,
    defender_hits   INTEGER NOT NULL,
    PRIMARY KEY (match_id, seq)
);
