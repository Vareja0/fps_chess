-- Balance report (#67, plan docs/plans/balance-report.md): the recorded duels
-- read out for tuning the weapons and traits (docs/game-design.md, "Balance
-- tuning"). Read-only. Run it with psql:
--   docker compose exec -T postgres psql -U fps_chess -d fps_chess -f - < docs/balance/duel-report.sql
--
-- Counted duels: eliminated or timed out; abandoned duels are left out.
-- Every output column is text, so psql shows the values as computed.
-- Each section is one statement and stands alone; each repeats the piece
-- table (piece, tier, weapon), which mirrors shared/src/weapons.rs (a test
-- checks every copy). Do not put a semicolon in a comment.

-- report: pairings
-- Per piece pair, whoever attacked: the better (higher tier) piece's win
-- rate against its tier gap's target band. Same tier: the alphabetically
-- first piece; a piece against itself: the attacker (attacker bias).
WITH piece (piece, tier, weapon) AS (VALUES
    ('pawn', 1, 'pistol'), ('knight', 2, 'shotgun'), ('bishop', 2, 'smg'),
    ('rook', 3, 'assault_rifle'), ('king', 3, 'assault_rifle'), ('queen', 4, 'heavy')),
counted AS (
    SELECT d.attacker_piece, d.defender_piece, d.winner, a.tier AS a_tier, b.tier AS d_tier
    FROM duels d
    JOIN piece a ON a.piece = d.attacker_piece
    JOIN piece b ON b.piece = d.defender_piece
    WHERE d.reason IN ('eliminated', 'timeout')),
sided AS (
    SELECT *, a_tier > d_tier OR (a_tier = d_tier AND attacker_piece <= defender_piece) AS attacker_better
    FROM counted),
pair AS (
    SELECT
        CASE WHEN attacker_better THEN attacker_piece ELSE defender_piece END AS better,
        CASE WHEN attacker_better THEN defender_piece ELSE attacker_piece END AS other,
        greatest(a_tier, d_tier) AS better_tier,
        abs(a_tier - d_tier) AS gap,
        attacker_better,
        (winner = 'attacker') = attacker_better AS better_won,
        attacker_piece = defender_piece AS mirror
    FROM sided),
grouped AS (
    SELECT better, other, better_tier, gap, bool_or(mirror) AS mirror,
        count(*) AS duels,
        count(*) FILTER (WHERE better_won) AS wins,
        count(*) FILTER (WHERE attacker_better) AS attacking,
        count(*) FILTER (WHERE attacker_better AND better_won) AS attacking_wins,
        count(*) FILTER (WHERE NOT attacker_better AND better_won) AS defending_wins
    FROM pair
    GROUP BY better, other, better_tier, gap),
banded AS (
    SELECT *, 100.0 * wins / duels AS pct, 45 + 10 * least(gap, 3) AS low
    FROM grouped)
SELECT
    better,
    other,
    gap::text AS tier_gap,
    duels::text AS duels,
    wins::text AS better_wins,
    round(pct, 1)::text AS better_win_pct,
    attacking::text AS better_attacking,
    CASE WHEN mirror OR attacking = 0 THEN NULL
        ELSE round(100.0 * attacking_wins / attacking, 1)::text END AS better_attacking_win_pct,
    CASE WHEN mirror OR duels = attacking THEN NULL
        ELSE round(100.0 * defending_wins / (duels - attacking), 1)::text END AS better_defending_win_pct,
    low || '-' || (low + 10) AS band,
    CASE WHEN duels < 30 THEN 'low sample'
        WHEN pct BETWEEN low AND low + 10 THEN 'in band'
        ELSE 'out of band' END AS verdict
FROM banded
ORDER BY better_tier DESC, better, other;

-- report: pieces
-- Per piece over its counted duels, as attacker and as defender. Each piece
-- has one weapon and one trait: a trait is judged here, once its weapon's
-- pairs are in band.
WITH piece (piece, tier, weapon) AS (VALUES
    ('pawn', 1, 'pistol'), ('knight', 2, 'shotgun'), ('bishop', 2, 'smg'),
    ('rook', 3, 'assault_rifle'), ('king', 3, 'assault_rifle'), ('queen', 4, 'heavy')),
side AS (
    SELECT attacker_piece AS piece, true AS attacking, winner = 'attacker' AS won
    FROM duels WHERE reason IN ('eliminated', 'timeout')
    UNION ALL
    SELECT defender_piece, false, winner = 'defender'
    FROM duels WHERE reason IN ('eliminated', 'timeout')),
grouped AS (
    SELECT s.piece, p.tier,
        count(*) AS duels,
        count(*) FILTER (WHERE won) AS wins,
        count(*) FILTER (WHERE attacking) AS attacking,
        count(*) FILTER (WHERE attacking AND won) AS attacking_wins,
        count(*) FILTER (WHERE NOT attacking AND won) AS defending_wins
    FROM side s JOIN piece p ON p.piece = s.piece
    GROUP BY s.piece, p.tier)
SELECT
    piece,
    duels::text AS duels,
    wins::text AS wins,
    round(100.0 * wins / duels, 1)::text AS win_pct,
    CASE WHEN attacking = 0 THEN NULL
        ELSE round(100.0 * attacking_wins / attacking, 1)::text END AS attacking_win_pct,
    CASE WHEN duels = attacking THEN NULL
        ELSE round(100.0 * defending_wins / (duels - attacking), 1)::text END AS defending_win_pct
FROM grouped
ORDER BY tier, piece;

-- report: weapons
-- Accuracy per weapon: hits over shots, both sides (every shotgun pellet is
-- a shot). The rook and the king both fire the assault rifle.
WITH piece (piece, tier, weapon) AS (VALUES
    ('pawn', 1, 'pistol'), ('knight', 2, 'shotgun'), ('bishop', 2, 'smg'),
    ('rook', 3, 'assault_rifle'), ('king', 3, 'assault_rifle'), ('queen', 4, 'heavy')),
fired AS (
    SELECT attacker_piece AS piece, attacker_shots AS shots, attacker_hits AS hits
    FROM duels WHERE reason IN ('eliminated', 'timeout')
    UNION ALL
    SELECT defender_piece, defender_shots, defender_hits
    FROM duels WHERE reason IN ('eliminated', 'timeout')),
grouped AS (
    SELECT p.weapon, sum(f.shots) AS shots, sum(f.hits) AS hits,
        array_position(ARRAY['pistol', 'shotgun', 'smg', 'assault_rifle', 'heavy'], p.weapon) AS ord
    FROM fired f JOIN piece p ON p.piece = f.piece
    GROUP BY p.weapon
    HAVING sum(f.shots) > 0)
SELECT
    weapon,
    shots::text AS shots,
    hits::text AS hits,
    round(100.0 * hits / shots, 1)::text AS accuracy_pct
FROM grouped
ORDER BY ord;

-- report: fight_time
-- How long the eliminations took, ms (timeouts all last the time limit).
SELECT
    count(*)::text AS eliminations,
    round(avg(duration_ms))::text AS avg_ms,
    round((percentile_cont(0.5) WITHIN GROUP (ORDER BY duration_ms))::numeric)::text AS median_ms
FROM duels
WHERE reason = 'eliminated';

-- report: timeouts
-- Timeouts over counted duels. Target: under 10% (at or over: damage too
-- low, or the arenas too safe).
SELECT
    count(*)::text AS counted,
    count(*) FILTER (WHERE reason = 'timeout')::text AS timeouts,
    round(100.0 * count(*) FILTER (WHERE reason = 'timeout') / nullif(count(*), 0), 1)::text AS timeout_pct,
    CASE WHEN count(*) = 0 THEN NULL
        WHEN 100.0 * count(*) FILTER (WHERE reason = 'timeout') / count(*) >= 10 THEN 'high'
        ELSE 'ok' END AS verdict
FROM duels
WHERE reason IN ('eliminated', 'timeout');

-- report: arena_sides
-- Per arena (retired arenas too), how often the duelist at White's spawn
-- wins: the attacker when White attacked, else the defender.
SELECT
    arena,
    count(*)::text AS duels,
    count(*) FILTER (WHERE (winner = 'attacker') = (attacker_color = 'white'))::text AS white_spawn_wins,
    round(100.0 * count(*) FILTER (WHERE (winner = 'attacker') = (attacker_color = 'white')) / count(*), 1)::text
        AS white_spawn_win_pct
FROM duels
WHERE reason IN ('eliminated', 'timeout')
GROUP BY arena
ORDER BY arena;
