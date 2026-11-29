# Plan: balance report

Issue: #67. Builds on [duel-detail](duel-detail.md) (#39: the `duels` table, one row per decided duel of a recorded
match). Glossary: **Balance report**, **Tier gap**, **Duel**, **Attacker**, **Defender**, **Spawn**, **Arena**.

## Goal

A **Balance report** over the recorded duels, and the targets and procedure for tuning the weapons and traits with
it, written into `docs/game-design.md`. The tuning itself waits for data.

## Out of scope

- Changing any number in `shared/src/weapons.rs` or `shared/src/movement.rs` (D2: 4 duels on record locally, none
  reachable from production here; a change now would be a guess). The first tuning pass is a later task, once D3's
  sample is met.
- An admin endpoint or an admin role (D1).
- Recording more than today's `duels` columns (trait use, damage per hit, distances).
- Duels of guest-only matches (never recorded); practice (never recorded).

## Decisions

| # | Decision |
|---|---|
| D1 (Q1) | The report is one SQL script, `docs/balance/duel-report.sql`, run with `psql -f`. Locally: `docker compose exec -T postgres psql -U fps_chess -d fps_chess -f - < docs/balance/duel-report.sql`; production: the same `psql` inside the stack's Postgres container on the host (`docs/deploy-ssm.md` reaches the host with `aws ssm send-command`). Read-only: only `SELECT` / `WITH` statements, no psql meta-commands (the test runs each statement through sqlx). No endpoint, no new role. |
| D2 (Q2) | This issue ships the report, the targets and the tuning procedure; no tuning numbers change. |
| D3 (Q3) | **Minimum sample**: a weapon changes only on the evidence of piece pairs with at least 30 counted duels each; no tuning pass before 300 counted duels overall (D5). The report marks a pair under 30 counted duels `low sample`. Traits are not recorded: a trait is judged only by its piece's overall win rate (section `pieces`) once the weapon pairs are in band, and changed one at a time. |
| D4 (Q4) | **Tiers**: pawn 1, knight 2, bishop 2, rook 3, king 3, queen 4 (`shared::weapons::stats(weapon_for(piece)).tier`). **Target bands** for the better piece's win rate, whoever attacks: tier gap 0 → 45–55% (for the alphabetically first piece; for a piece against itself, the attacker), 1 → 55–65%, 2 → 65–75%, 3 → 75–85%. Bounds inclusive, compared on the unrounded rate. Outside its band with at least 30 duels: `out of band`, a candidate to tune. |
| D5 (Q5) | **Counted duels**: `reason` `eliminated` or `timeout`; `abandoned` duels are left out of every section. **Timeout rate** = timeouts / counted duels; target under 10% (at or over: damage too low or the arenas too safe). |
| D6 (Q6) | Six sections, in this order, one query each: (1) **pairings**: per unordered piece pair, with the attacker split; (2) **pieces**: per piece over its counted duels, as either side; (3) **weapons**: accuracy per weapon (hits / shots; every shotgun pellet is a shot; rook and king pool under the assault rifle); (4) **fight time**: average and median `duration_ms` of eliminations; (5) **timeouts**: the timeout rate; (6) **arena sides**: per arena (every arena on record, retired ones included), the win rate of the duelist at White's spawn (the attacker when `attacker_color` is white, else the defender). |
| D7 (Q7) | A `pg_` server test loads known duels into a fresh database, runs each of the script's queries, and checks every row against hand-worked literals. |
| D8 | The script marks each query with a line `-- report: <name>` (`pairings`, `pieces`, `weapons`, `fight_time`, `timeouts`, `arena_sides`); the test splits on those markers. Percentages are `numeric` rounded to one decimal, times rounded to whole ms (`round(percentile_cont(0.5) ...)`); every output column is cast to `text` in the script itself (stable `psql` output; the test reads `Option<String>`). Each section is exactly one statement; no `;` inside comments or strings. The test splits on the markers first, then strips `--` comments. |
| D9 | The piece table `(piece, tier, weapon)` lives in the script, a `VALUES` list repeated at the head of each query that needs it (each query stands alone), and a test checks every copy against `shared::weapons` (`stats(weapon_for(piece)).tier` and the weapon's snake_case name); noted in CLAUDE.md's hand-mirrored list (tier and weapon). |
| D10 | A piece against itself: both attacker-split columns NULL; its 45–55 band reads as attacker bias, not tier balance. Rook vs king (one weapon) tests only the traits. `attacker_piece` is the piece that moved (before promotion); `promotion` is not used. `fight_time` and `timeouts` are plain aggregates without `GROUP BY` (one row even when empty). |

## Output columns

1. `pairings`: `better`, `other` (the higher-tier piece first; same tier: alphabetical; a piece against itself:
   both the same), `tier_gap` (0..3), `duels`, `better_wins`, `better_win_pct`, `better_attacking` (duels the better
   piece attacked), `better_attacking_win_pct` (NULL with none), `better_defending_win_pct` (NULL with none), `band`
   (`45-55`, `55-65`, `65-75`, `75-85`), `verdict` (`low sample` | `in band` | `out of band`). For a piece against
   itself, `better` is the attacker: `better_wins` are attacker wins. Sorted by better tier desc, better, other.
2. `pieces`: only pieces that fought: `piece`, `duels`, `wins`, `win_pct`, `attacking_win_pct`,
   `defending_win_pct` (NULL with no such duels). Sorted by tier, then name.
3. `weapons`: only weapons that fired: `weapon` (`pistol`, `shotgun`, `smg`, `assault_rifle`, `heavy`, in this
   order), `shots`, `hits`, `accuracy_pct`.
4. `fight_time`: one row: `eliminations`, `avg_ms`, `median_ms` (NULL when none).
5. `timeouts`: one row: `counted`, `timeouts`, `timeout_pct` (NULL when none counted), `verdict` (`ok` under 10%,
   `high` at or over, NULL when none counted).
6. `arena_sides`: `arena`, `duels`, `white_spawn_wins`, `white_spawn_win_pct`. Sorted by arena.

## Expected behaviours (tests)

`server/src/storage/balance_report.rs` (test-only). Fixture: a helper inserts one `matches` row (literal INSERT,
`time_control` defaulted) after `TestDb::fresh()`, then each duel with a literal INSERT through a small `duel(...)`
helper (piece, piece, attacker colour, winner, reason, duration, arena, shots and hits).

- R1 pairings: pawn vs queen: 2 eliminations where the queen wins (one with the pawn attacking, one with the queen
  attacking) and 1 timeout where the pawn (attacking) wins on more health, plus 1 abandoned duel: 3 duels, `queen`
  better, gap 3, 2 wins, 66.7%, attacking 1 at 100.0%, defending 50.0%, band `75-85`, `low sample`. Rook vs bishop,
  30 duels, rook wins 18: gap 1, 60.0%, `in band`. Knight vs bishop, 30 duels, bishop wins 21: `bishop` first,
  gap 0, 70.0%, `out of band`. Rook vs rook, 2 duels, the attacker wins 1: `rook`, `rook`, gap 0, 50.0%, split columns NULL. A pawn capture with `promotion` set counts as the pawn.
- R2 pieces: a piece's attacking and defending wins add to its wins; a piece only ever attacking has NULL
  `defending_win_pct`; a piece that never fought is absent.
- R3 weapons: rook and king shots pool under `assault_rifle`; both sides' shots and hits count; an abandoned
  duel's shots do not; a weapon with no shots is absent.
- R4 fight time: eliminations only; average and median (rounded) of the fixture's durations.
- R5 timeouts: the rate over counted duels, abandoned excluded; `high` at or over 10%.
- R6 arena sides: White's spawn duelist by `attacker_color`, per arena, including an arena not in the pool.
- R7 the script: comments stripped, split on `;`, every statement starts with `SELECT` or `WITH`, no line starts
  with `\`; the markers are the sections built so far, in D6 order (all six from slice 3).
- R8 an empty table: no error; the per-group sections return no rows, `fight_time` and `timeouts` one row of zero
  counts and NULLs.
- R9 every piece table in the script matches `shared::weapons` (tier and weapon).

## Affected files

- New: `docs/balance/duel-report.sql`; `server/src/storage/balance_report.rs` (test-only module, `#[cfg(test)] mod`
  line in `server/src/storage/mod.rs`; reads the script with `include_str!`).
- `docs/game-design.md`: a "Balance tuning" section (tiers, bands, minimum sample, timeout target, the procedure: run
  the report, change one weapon or trait at a time, mind the skill confound (accounts only, friends in private
  matches, rating gaps), record each change and its reason in that section's change log); the open question "Exact weapon stats, trait cooldowns and distances" points at it; links the script; the change
  log starts empty. **Counted duels**, **Minimum sample** and **Timeout rate** stay plan and design-doc terms, not glossary.
- `GLOSSARY.md` (**Balance report**, **Tier gap**), `CLAUDE.md` = `AGENTS.md` (the command; the tier mirror).

## Slices

1. Script with `pairings` + the test harness, fixture, R1, R7 (so far), R9.
2. `pieces`, `weapons` (R2, R3).
3. `fight_time`, `timeouts`, `arena_sides` (R4–R6), R7 (all six), R8.
4. Docs: `docs/game-design.md` tuning section, CLAUDE.md = AGENTS.md.
