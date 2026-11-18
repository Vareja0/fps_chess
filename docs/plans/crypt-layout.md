# Plan: a designed crypt layout

Issue: #36. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Arena**, **Cover**, **Ramp**, **Trait**, **Duelist**),
plans [crypt-arena](crypt-arena.md) (layout file, generator, symmetry), [ramps](ramps.md) (D3, D10), [traits](traits.md).
Qn = the grilling questions of #36 (all answered "yes" to the recommendation).

## Goal

Replace the crypt's scattered first-pass interior with a designed one: three lanes with a clear cover rhythm, a
contested centre court, one pair of purposeful platforms, spots that suit each piece's trait, and close- as well as
long-range areas — plus tooling that draws the layout and tests that keep every layout navigable.

## Out of scope

The perimeter (walls, fences, gates, corner pillars: layout pieces 0–49 stay as they are); new kit pieces; more arenas
(#27); see-through cover; balance numbers (weapons, traits). The playtest is the user's, after merge (Q7).

Supersedes the interior of plan crypt-arena D1 and the four ramps of plan ramps D10 (now two, D4 below).
Every piece listed is placed together with its mirror at (−x, −z), rot + 180; rotation is 0 unless stated.

## Rules kept (crypt-arena D1, ramps D10)

Room x ∈ [−20, 20], z ∈ [−28, 28]; spawns (0, 0, ±20); point symmetry (every piece at (x, z) rot r has a partner at
(−x, −z) rot r + 180); kit pieces only, 90° rotations; the line x = 0 between the spawns clear at eye height.

## Simplified (follow-up, after the user found the first version too messy)

The first version (50 interior pieces) read as cluttered. Same idea, fewer and bigger blocks — 24 interior pieces,
these replace D1, D3, D5–D7 below (D2's statues and low covers, D4's platforms and ramps are kept, reduced):

| # | Decision |
| --- | --- |
| S1 | **Dividers**: one solid fence wall per lane edge per half: fences rot 90 at x = ±7.5, z = ±10.7 and ±15 (two end to end, \|z\| 8.5–17.2); the centre (\|z\| < 8.5) and the spawn ends (\|z\| > 17.2) are open. No chains. |
| S2 | **Court**: the rook statues at (±1.5, 0, 0) and one diagonal pair of pillars, (3.8, 0, 3.8) / (−3.8, 0, −3.8). |
| S3 | **Centre lane**: one low cover per side, (3, 0, −14) / (−3, 0, 14). |
| S4 | **Flanks**: the platform (14, 0, −7) and its ramp (14, 0, −11) rot 180 (mirrors kept); a high cover near each spawn, (12, 0, −20) / (−12, 0, 20); a pawn statue mid-flank, (12, 0, 6) / (−12, 0, −6). |
| S5 | **Braziers**: only the two by the spawns, (4, 0, −23.5) / (−4, 0, 23.5). |
| S6 | **Tests**: L2 becomes "two fences end to end per half on x = ±7.5, centre opening edge at \|z\| ≈ 8.5, spawn-end edge at ≈ 17.2"; L3 becomes "exactly 4 tall pieces in the court"; a new guard keeps the interior at ≤ 30 pieces (boxes + ramps). L1, L4, L5 unchanged. |

## The layout

`node client/scripts/arena-map.mjs shared/arenas/crypt.json` (White's spawn at the bottom, z = −20):

```
  28 #########################################
  26 #                                       #
  24 #              oo                       #
  22 #                                       #
  20 #      oo           S                   #
  18 #                                       #
  16 #           #              #            #
  14 #           #   ___        #            #
  12 #    ///    #              #            #
  10 #    ///    #              #            #
   8 #   PPPPP                               #
   6 #   PPPPP                      oo       #
   4 #                      ##               #
   2 #                                       #
   0 #                 ## ##                 #
  -2 #                                       #
  -4 #               #                       #
  -6 #      oo                       PPPPP   #
  -8 #                               PPPPP   #
 -10 #           #              #     ///    #
 -12 #           #              #     ///    #
 -14 #           #         ___  #            #
 -16 #           #              #            #
 -18 #                                       #
 -20 #                   S          oo       #
 -22 #                                       #
 -24 #                      oo               #
 -26 #                                       #
 -28 #########################################
     # wall/full cover  o 2-2.85 m  = 1.2-2 m  _ low  P platform  / ramp  S spawn
```

## Decisions

| # | Decision |
| --- | --- |
| D1 | **Lanes** (Q1): centre lane x ∈ [−5, 5]; flank lanes \|x\| ∈ [8.5, 20]; **dividers** on x = ±7.5 made of separate pieces with gaps of ≥ 1.5 m between them. East divider (the west one is its mirror), south to north: fence rot 90 at z −21, high cover rot 90 at z −15.5, chain rot 90 at z −10, pillar at z −4.5, low cover rot 90 at z 0, pillar at z 4.5, chain rot 90 at z 10, high cover rot 90 at z 15.5, fence rot 90 at z 21 (symmetric in z, so both dividers read the same). |
| D2 | **Centre line** (Q2): kept clear; mid-range pieces flank it within ≈ 1.5 m — rook statues at (±1.5, 0, 0) (a 1.5 m wide gap on the line), pawn statues at (2.2, 0, 12) / (−2.2, 0, −12). Centre-lane rhythm seen from White's spawn northwards: low cover (3, 0, −16) rot 0, pawn statue (−2.2, 0, −12) (the mirror of (2.2, 0, 12)), low cover (3, 0, −9) rot 0, court, then the mirrors. |
| D3 | **Court** (Q3) around z ∈ [−6, 6]: four gothic pillars at (±3.8, 0, ±3.8), the two rook statues of D2, braziers at (5, 0, 6.5) / (−5, 0, −6.5) (clear of the divider opening between the pillar at z 4.5 and the chain at z 10). Entries from the centre lane (north, south) and from each flank through the divider gaps beside the low cover at z 0. |
| D4 | **Platforms** (Q4): exactly two: (14, 0, −7) (White's side) and its mirror (−14, 0, 7). Each has one ramp facing its own spawn: (14, 0, −11) rot 180 (rises +z into the platform) and the mirror (−14, 0, 11) rot 0, both `ramp: { top: 0.9 }`. Accepted: at 0.9 m the platforms can also be jumped onto (a jump reaches ≈ 1.06 m), so the ramp is the walk-up way, not a gate; the playtest watches platform dominance. |
| D5 | **Flank cover** (east flank; the west flank is its mirror): low cover (11, 0, −18) rot 0, high cover (14.5, 0, −22) rot 90, high cover (11, 0, −1) rot 90, pawn statue (12, 0, 5), low cover (11.5, 0, 13) rot 0, high cover (13, 0, 19) rot 0. |
| D6 | **Traits** (Q5): knight — the divider chains at (±7.5, 0, ±10) are cover only it can hop over (1.45 m > a normal jump's ≈ 1.06 m), a quick flank↔court swap (others walk round through the gaps); rook — a clear run along each long wall, x ∈ [16.5, 19.5] for z ∈ [−24, 24] (no interior piece reaches x > 16.03); bishop — the ≥ 1.5 m divider gaps, entered diagonally; king — cover pieces ≈ 4 m apart along the lanes as blink hops; queen/pawn — the lanes. The knight, rook and bishop spots are tested (L2, L4); the king/queen/pawn ones are design intent for the playtest. |
| D7 | **Spawn framing**: braziers at (4, 0, −23.5) / (−4, 0, 23.5) behind-beside each spawn. |
| D8 | **Map tool** (Q6): `client/scripts/arena-map.mjs <arena.json>` prints a top-down ASCII map: rows z = 28, 26, …, −28 (29 rows), columns x = −20 … 20 (41); a cell shows the first box (layout order, bounds excluded) containing the point (x, z), (x + 0.5, z) or (x, z + 0.5), else a ramp containing one of them, else floor; `S` overrides at the spawns. Glyphs: `#` ≥ 2.85 m, `o` 2–2.85 m, `=` 1.2–2 m, `_` < 1.2 m, `P` platform, `/` ramp, `S` spawn, space = floor. The plan and #36 get its output. |
| D9 | **Navigability tests** (Q6), in `shared/src/arena.rs`, for `crypt()`: (a) **reachability** — a flood fill (4-neighbour) on a 0.25 m grid of feet positions over the room where the body (±0.4 m, 1.8 m tall, standing on the floor) overlaps no box (bounds included, so the room edge holds; platform boxes block, their tops are not part of the fill; ramp footprints are walkable — reaching each platform is L1's ramp-meets-platform check): every free cell is reachable from both spawns; (b) **no slivers** — for every two boxes, excluding the bounds and pairs where both are perimeter pieces (layout 0–49, i.e. boxes touching the room edge within 0.5 m), whose footprints overlap in one horizontal axis's projection, their gap along the other axis is not in (0.05, 0.8) m. |

## Expected behaviours (tests)

`shared/src/arena.rs` (all on `crypt()`):
- L1. Exactly 2 platforms and 2 ramps; each ramp leads onto a platform (the existing `the_crypt_has_four_ramps…` test,
  edited to 2 and renamed in slice 2).
- L2. Dividers: at least 7 boxes, each at least 1.0 m tall, centred within 0.3 m of x = 7.5 (and of −7.5) with
  z ∈ [−24, 24]; every gap between consecutive ones along z is ≥ 1.5 m.
- L3. Court: ≥ 6 boxes at least 2.3 m tall centred within |x| ≤ 5, |z| ≤ 5.
- L4. Rook run: no box other than the perimeter's intrudes on x ∈ [16.5, 19.5] (or its mirror) for z ∈ [−24, 24].
- L5. Reachability (D9a) and no slivers (D9b).
- Existing: point symmetry, enclosure, spawns clear and in sight, ramps meet platforms with no intrusion.

`client/scripts/arena-model.test.ts`: the existing crypt fit and recompose tests on the new layout; a test that
`arena-map.mjs` on the crypt prints 29 rows, `S` on both spawn rows and `#` walls on the outer rows.

Manual (the user, after merge): one duel per weapon tier; watch for dead lanes, unfair sightlines from spawn,
platform dominance.

## Affected files

`client/assets-src/arenas/crypt.layout.json` (pieces 50+ rewritten), `shared/arenas/crypt.json`,
`client/public/models/arenas/crypt.glb` (regenerated), `client/scripts/arena-map.mjs` (new),
`client/scripts/arena-model.test.ts`, `shared/src/arena.rs`, `docs/game-design.md` (crypt description), this plan
(sketch), CLAUDE.md (map command).

## Slices

1. `arena-map.mjs` (written alongside the plan) + its test (on the current crypt).
2. Layout tests L1–L5 (RED on the current layout; the reachability and sliver checks may already pass and stay as
   guards).
3. The new interior (D1–D7) → GREEN; regenerate the model; paste the map into this plan.
4. Docs (game-design crypt text; the ramps plan D10 and crypt-arena D1 point here); post the map on #36.
