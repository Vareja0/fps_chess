# Plan: a new map pool: Crucible, Crossroads, Monolith and Split

Source: the user's four top-down layout drawings (`~/Downloads/Mpas/arena-1v1-layout`, a 4-page deck "1v1 Duel
Arena Map Pool — 4 Layouts": FOUNDRY-04 "Crucible", STATION-02 "Crossroads", SANCTUM-07 "Monolith", HELIX-09
"Split"). Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Arena**, **Arena pool**, **Spawn** (new), **Cover**, **Ramp**,
**Arena model**), [ADR-0004](../adr/0004-captures-resolved-by-fps-duel.md), plans [arena-pool](arena-pool.md),
[crypt-arena](crypt-arena.md), [crypt-layout](crypt-layout.md), [ramps](ramps.md).
Qn = the grilling questions (all answered "yes" to the recommendation).

## Goal

Duels are fought in four new small arenas, one per drawing, built from the existing arena kit. These four replace the
crypt and the courtyard in the **arena pool**. Each arena declares its own two **spawns**.

## Out of scope

- New kit pieces or any-size blocks (Q3).
- Sunken floors: the pit and the trench become flat floor (Q4).
- Overshield and relic pickups (Q5).
- Deleting the crypt or the courtyard: their files and tests stay, but `pool()` no longer returns them (Q1).
- The placeholder stays test-only.
- A wall colour for the new arenas' invisible bounds in the box blockout. It shows only until the model loads (≈ 1 s). `isWallBox` is true only for a box wider than 40 m or deeper than 50 m. The new bounds are 20 × 1 m, so the blockout paints them in the cover colour. Accepted; no test.
- Balance (weapons, traits) and the playtest, which the user does after the merge.

## Decisions

| # | Decision |
| --- | --- |
| D1 | **Pool** (Q1): `pool()` returns `[crucible(), crossroads(), monolith(), split()]`, in that order. `crypt()` and `courtyard()` stay as functions and files, outside the pool. The selection rule (plan arena-pool D1/D6: random, never the previous arena) is unchanged. In test builds the match's default pool stays `vec![crypt()]`. |
| D2 | **Size** (Q2): as drawn, 18 × 18 m. The room is x, z ∈ [−9, 9]. The drawing's north is +z and east is +x; drawing pixel (px, py) maps to x = (px − 348) / 25, z = (380 − py) / 25. |
| D3 | **Kit only** (Q3, Q10). Drawing elements map to kit pieces: full walls → `Parede_Tijolo_Game` (2.9 m tall, overlapping for lengths between 4 m multiples); short wall stubs and containers → `Cobertura_Alta_2m` (2.38 m); crates → `Cobertura_Baixa_2m` (1.06 m); pillars → `Pilar_Gotico_4m`; bastions and the monolith → `Estatua_Torre`; catwalks, decks and the central platform → `Plataforma_Elevada_4m` (0.9 m; drawn +1.5 m / +1.0 m become 0.9 m); ramps → `Rampa_Pedra_4m` `{top: 0.9}`. Pieces are moved from the drawing as needed (aim: ≤ 1 m, not tested) to fit the kit; the guards (D7) are the acceptance test. Pieces may sit at y = 0.9 on a platform (the monolith, the Split deck crates); `compose-arena.mjs` already honours `pos[1]`. |
| D4 | **Flat floor** (Q4): the Crucible pit and the Crossroads trench are open floor; the Crossroads bridge is dropped. **No pickups** (Q5): the power-up spots are open floor (Monolith: its statue sits on the platform). |
| D5 | **Spawns** (Q6, Q8): `Arena` gains `spawns: [[f32; 3]; 2]` = [White's, Black's] (drawing spawn A = White, spawn B = Black). It is required in JSON. Each layout file has a `spawns` array that `compose-arena.mjs` copies into the generated arena JSON (key order `name, spawns, boxes, ramps`). The crypt and courtyard layouts get `[[0,0,-20],[0,0,20]]`, and `placeholder()` gets the same in code (its fixture is regenerated). The server's `spawn(side)` becomes `spawn(arena, side)`: the position is `arena.spawns[side]` and the yaw faces the other spawn, `spawn_yaw(from, to) = atan2(-(to.x − from.x), -(to.z − from.z))`. The forward vector is (−sin yaw, −cos yaw). For the crypt this gives ±π for White (which ±π depends on the sign of zero; the two are the same facing) and 0 for Black. Tests compare forward vectors. The implementation also normalises −0 (`-dx + 0.0`), so the crypt still gets exactly π for White and its existing test stays bit-exact. `WHITE_SPAWN`/`BLACK_SPAWN` are removed. Both call sites change: `Duel::start` (`duel/mod.rs` ≈ l.156) and the rejoin view (≈ l.408, which reads `self.arena`). The client mirror is `Arena.spawns: [Vec3, Vec3]` in `client/src/net/protocol.ts`, which the client does not otherwise use. |
| D6 | **Names** (Q9): `crucible`, `crossroads`, `monolith`, `split`. Files: `client/assets-src/arenas/<name>.layout.json`, `shared/arenas/<name>.json`, `client/public/models/arenas/<name>.glb`. Each name is stored as-is in `duels.arena`. |
| D7 | **Guards** (Q7): the arena tests derive the room from the four 30 m bounds (their inner faces) instead of ±20 / ±28. That covers `perimeter()` (within 0.5 m of the room edge), enclosure, the reachability grid (0.25 m over the room) and the start and end cells (the arena's spawns). They loop over every arena built from the kit (`kit_arenas()` test helper = `pool()` + crypt + courtyard): point symmetry (boxes, ramps, spawns), enclosure (one 30 m bound per side covering it), spawns clear of every box, spawns ≥ 8 m apart, reachability from both spawns with no sealed pockets, no slivers in (0.05, 0.8) m, and ramps flush onto platforms with their mirrors. The spawn line-of-sight check stays only for the crypt and the courtyard. That the new maps' spawns need not see each other is a design decision (Q7): Crucible, Crossroads and Split draw walls in front of their spawns, and Monolith puts the monolith between them. So no shot can land at the duel's start. The duel countdown (#45) already allows only aiming then. Crypt L2–L4, the simplicity test and courtyard C1–C3 are unchanged. |
| D8 | **Perimeter** (shared by the four layouts, pieces 0–23): brick walls rot 0 at z = ±9.35 and rot 90 at x = ±9.35 (each mirrored, rot + 180), centred at −7, −3.5, 0, 3.5, 7 along the side; gothic pillars at the four corners (±9.3, ±9.3). Bounds: 30 m tall boxes x, z ∈ [9, 10] per side, spanning [−10, 10]. Floor: `Piso_Xadrez_4m` from (−10, −10) to (10, 10). |
| D9 | **Map tool** (`client/scripts/arena-map.mjs`): the room comes from the bounds' inner faces. One rule: a room whose larger side is ≤ 20 m prints 0.5 m columns and rows (37 × 37 for 18 × 18 m), and any larger room prints as today (1 m columns, 2 m rows: the crypt's 29 rows × 41 columns, unchanged). `S` is placed at the arena's `spawns`, not at (0, ±20). |
| D10 | **Docs**: `docs/game-design.md` Arena section describes the four maps and the per-arena spawns, and keeps the crypt and courtyard as retired. `CLAUDE.md` + `AGENTS.md` current-code line ("the **arena pool** (Crucible, Crossroads, Monolith, Split …)"). `client/assets-src/CREDITS.md` arena kit line lists the new layouts. This plan gets the final map-tool output. |

## The maps

Interior pieces as planned (two dropped, see below), NW/one-side half (each also placed at its point mirror (−x, −z), rot + 180; `pos` = (x, z), rot 0
unless stated):

- **Crucible**: spawns (−6.7, 7.2) / (6.7, −7.2). Spawn-room south wall W (−7, 5.5); ~~east jamb HC rot 90 (−4, 8.2)~~ (dropped);
  north corridor walls W (−1.4, 6.6), W (2.2, 6.6); containers HC (0.9, 4.9), HC rot 90 (4.4, 4.6); crates LC (−4.4, 3.4),
  (1.6, 3.0), (−3, −0.4); pillar (−2.6, 1.6); west catwalk PL (−7, −1) with its ramp RA rot 180 (−7, −5) rising north.
- **Crossroads**: spawns (0, 7.4) / (0, −7.4). North divider W (−4.3, 5.9), (−2.75, 5.9), (2.75, 5.9), (4.3, 5.9), ends HC
  (±8.2, 5.9) (doors at x ≈ ±6.9 and x = 0); lane walls W rot 90 (±4.1, 3.6); crates LC rot 90 (−6.6, 3), (6.6, 3.4), LC
  (±1.8, 3.4); container HC (−2, 1.6).
- **Monolith**: spawns (−7.2, 0) / (7.2, 0). Alcove walls W (−7, ±1.9), gate pillar (−5, 0); bastions ST (±5.7, 5.7); ring
  pillars (±3.4, 3.8); central PL (0, 0) with ST on it at y 0.9 (self-mirrored: placed once); north ramp RA (0, 4.03) rising
  south onto it; crates LC (−2.6, 5.6), ~~LC rot 90 (−3.6, 1.3)~~ (dropped).
- **Split**: spawns (−6.5, −6.5) / (6.5, 6.5). Spawn wall HC (−8.2, −4.1), (−4.8, −4.1) with a door; NW deck PL (−7, 7),
  (−3, 7), (−7, 3) and its ramp RA rot 180 (−3.9, 2.97) rising north; crates on the deck LC (−7, 7) and (−2.6, 6.2) at y 0.9;
  core wall W (0, 2) and core pillars (±1.6, 1.2); container HC (−2, −4.6).

Final maps (the map tool, 0.5 m cells, north up). Changes from the draft list above, made to pass the guards: Crucible lost the spawn-room jamb (HC (−4, 8.2) sealed the north corridor's west end behind a 0.45 m gap); Monolith lost the crate pair LC rot 90 (∓3.6, ±1.3) (a 0.52 m sliver against the gate pillar).

CRUCIBLE (`node client/scripts/arena-map.mjs shared/arenas/crucible.json`)

```
  9.0 #####################################
  8.5 #                                   #
  8.0 #                                   #
  7.5 #                                   #
  7.0 #    S      ###############   ///// #
  6.5 #          ################   ///// #
  6.0 #########                     ///// #
  5.5 #########          ooo    oo  ///// #
  5.0 #########         oooo    ooo ///// #
  4.5 #                 oooo    ooo ///// #
  4.0 #       ____              ooo ///// #
  3.5 #      _____        ____      ///// #
  3.0 #      _____       _____    PPPPPPPP#
  2.5 #                   ____    PPPPPPPP#
  2.0 #           ###             PPPPPPPP#
  1.5 #           ###             PPPPPPPP#
  1.0 #PPPPPPPP   ##        _____ PPPPPPPP#
  0.5 #PPPPPPPP             _____ PPPPPPPP#
  0.0 #PPPPPPPP _____       _____ PPPPPPPP#
 -0.5 #PPPPPPPP _____             PPPPPPPP#
 -1.0 #PPPPPPPP _____        ##   PPPPPPPP#
 -1.5 #PPPPPPPP             ###           #
 -2.0 #PPPPPPPP             ###           #
 -2.5 #PPPPPPPP    ____                   #
 -3.0 #PPPPPPPP    _____       _____      #
 -3.5 # /////      ____        _____      #
 -4.0 # ///// ooo              ____       #
 -4.5 # ///// ooo    oooo                 #
 -5.0 # ///// ooo    oooo         #########
 -5.5 # /////  oo    ooo          #########
 -6.0 # /////                     #########
 -6.5 # /////   ################          #
 -7.0 # /////   ###############      S    #
 -7.5 #                                   #
 -8.0 #                                   #
 -8.5 #                                   #
 -9.0 #####################################
     # wall/full cover  o 2-2.85 m  = 1.2-2 m  _ low  P platform  / ramp  S spawn
```

CROSSROADS (`node client/scripts/arena-map.mjs shared/arenas/crossroads.json`)

```
  9.0 #####################################
  8.5 #                                   #
  8.0 #                                   #
  7.5 #                 S                 #
  7.0 #                                   #
  6.5 #ooo  ###########   ###########  ooo#
  6.0 #ooo ############# ############# ooo#
  5.5 #ooo  ###########   ###########  ooo#
  5.0 #        ###              ##        #
  4.5 #        ###              ##   __   #
  4.0 #   ___  ### ____   ____  ##  ___   #
  3.5 #   ___  ###______ ______ ##  ___   #
  3.0 #   ___  ###______ ______ ##  ___   #
  2.5 #   ___  ###              ##  ___   #
  2.0 #   ___  ###ooooo         ##        #
  1.5 #         # ooooo         #         #
  1.0 #            ooo                    #
  0.5 #                                   #
  0.0 #                                   #
 -0.5 #                                   #
 -1.0 #                    ooo            #
 -1.5 #         #         ooooo #         #
 -2.0 #        ##         ooooo###  ___   #
 -2.5 #   ___  ##              ###  ___   #
 -3.0 #   ___  ## ______ ______###  ___   #
 -3.5 #   ___  ## ______ ______###  ___   #
 -4.0 #   ___  ##  ____   ____ ###  ___   #
 -4.5 #   __   ##              ###        #
 -5.0 #        ##              ###        #
 -5.5 #ooo  ###########   ###########  ooo#
 -6.0 #ooo ############# ############# ooo#
 -6.5 #ooo  ###########   ###########  ooo#
 -7.0 #                                   #
 -7.5 #                 S                 #
 -8.0 #                                   #
 -8.5 #                                   #
 -9.0 #####################################
     # wall/full cover  o 2-2.85 m  = 1.2-2 m  _ low  P platform  / ramp  S spawn
```

MONOLITH (`node client/scripts/arena-map.mjs shared/arenas/monolith.json`)

```
  9.0 #####################################
  8.5 #                                   #
  8.0 #                                   #
  7.5 #                                   #
  7.0 #                                   #
  6.5 #     ###                   ###     #
  6.0 #    ####  _____/////       ####    #
  5.5 #    ####  _____/////       ####    #
  5.0 #    ####  ____ /////       ####    #
  4.5 #          ##   /////   ##          #
  4.0 #         ###   /////   ###         #
  3.5 #         ###   /////   ###         #
  3.0 #               /////               #
  2.5 #########       /////               #
  2.0 #########     PPPPPPPPP     #########
  1.5 #########     PPPPPPPPP     #########
  1.0 #             PPPPPPPPP             #
  0.5 #       #     PPPPPPPPP     #       #
  0.0 #   S  ###    PPPPPPPPP    ###  S   #
 -0.5 #       #     PPPPPPPPP     #       #
 -1.0 #             PPPPPPPPP             #
 -1.5 #########     PPPPPPPPP     #########
 -2.0 #########     PPPPPPPPP     #########
 -2.5 #               /////       #########
 -3.0 #               /////               #
 -3.5 #         ###   /////   ###         #
 -4.0 #         ###   /////   ###         #
 -4.5 #          ##   /////   ##          #
 -5.0 #    ####       ///// ____  ####    #
 -5.5 #    ####       /////_____  ####    #
 -6.0 #    ####       /////_____  ####    #
 -6.5 #     ###                   ###     #
 -7.0 #                                   #
 -7.5 #                                   #
 -8.0 #                                   #
 -8.5 #                                   #
 -9.0 #####################################
     # wall/full cover  o 2-2.85 m  = 1.2-2 m  _ low  P platform  / ramp  S spawn
```

SPLIT (`node client/scripts/arena-map.mjs shared/arenas/split.json`)

```
  9.0 #####################################
  8.5 #PPPPPPPPPPPPPPPP                   #
  8.0 #PPPPPPPPPPPPPPPP                   #
  7.5 #PPPPPPPPPPPPPPPP                   #
  7.0 #PPPPPPPPPPPPPPPP                   #
  6.5 #PPPPPPPPPPPPPPPP              S    #
  6.0 #PPPPPPPPPPPPPPPP                   #
  5.5 #PPPPPPPPPPPPPPPP                   #
  5.0 #PPPPPPPPPPPPPPPP   ooooo           #
  4.5 #PPPPPPPP////       ooooo oooo   ooo#
  4.0 #PPPPPPPP////        ooo  oooo   ooo#
  3.5 #PPPPPPPP////             oooo   ooo#
  3.0 #PPPPPPPP////                       #
  2.5 #PPPPPPPP//// #########             #
  2.0 #PPPPPPPP//// #########             #
  1.5 #PPPPPPPP//// #########             #
  1.0 #PPPPPPPP//// ###   ###             #
  0.5 #             ##     ##             #
  0.0 #                                   #
 -0.5 #             ##     ##             #
 -1.0 #             ###   ### ////PPPPPPPP#
 -1.5 #             ######### ////PPPPPPPP#
 -2.0 #             ######### ////PPPPPPPP#
 -2.5 #             ######### ////PPPPPPPP#
 -3.0 #                       ////PPPPPPPP#
 -3.5 #ooo   oooo             ////PPPPPPPP#
 -4.0 #ooo   oooo  ooo        ////PPPPPPPP#
 -4.5 #ooo   oooo ooooo       ////PPPPPPPP#
 -5.0 #           ooooo   PPPPPPPPPPPPPPPP#
 -5.5 #                   PPPPPPPPPPPPPPPP#
 -6.0 #                   PPPPPPPPPPPPPPPP#
 -6.5 #    S              PPPPPPPPPPPPPPPP#
 -7.0 #                   PPPPPPPPPPPPPPPP#
 -7.5 #                   PPPPPPPPPPPPPPPP#
 -8.0 #                   PPPPPPPPPPPPPPPP#
 -8.5 #                   PPPPPPPPPPPPPPPP#
 -9.0 #####################################
     # wall/full cover  o 2-2.85 m  = 1.2-2 m  _ low  P platform  / ramp  S spawn
```

## Expected behaviours (tests)

`shared/src/arena.rs`:
- A1: `pool()` names are exactly `["crucible", "crossroads", "monolith", "split"]`.
- A2: every kit arena (pool + crypt + courtyard) passes D7's guards. On the current code (crypt + courtyard only, room
  derived from bounds) this is green before the new maps exist. Each new map then passes them.
- A3: every arena's `spawns` are point mirrors of each other ((x, z) ↔ (−x, −z)) and are ≥ 8 m apart. The crypt and the
  courtyard have `[[0,0,-20],[0,0,20]]` and still see each other.
- A4: each new map is 18 × 18 m: its bounds' inner faces are at ±9.
- A5: Arena JSON without `spawns` fails to parse (required). The protocol golden-JSON test (`shared/src/protocol.rs` ≈ l.653–680) includes `"spawns"`. Fixtures that change: `shared/arenas/{placeholder,crypt,courtyard}.json` (regenerated), that golden test, and any client test fixture building an `Arena` (TypeScript's typecheck finds them).

`server/src/game/duel/…`:
- S1: for (0, 0, −20) → (0, 0, 20), (0, 0, 20) → (0, 0, −20), (−7.2, 0, 0) → (7.2, 0, 0) and (−6.5, 0, −6.5) → (6.5, 0, 6.5),
  the forward vector (−sin yaw, −cos yaw) of `spawn_yaw(from, to)` equals the unit vector from → to within 1e-5.
- S2: a duel started in an arena whose spawns are (−6.5, 0, −6.5) / (6.5, 0, 6.5): White's duelist starts at
  (−6.5, 0, −6.5) and Black's at (6.5, 0, 6.5), each with the facing yaw, in the `DuelStart`. A rejoin's `DuelStart` repeats
  them.
- Existing duel and match tests stay green (crypt spawns are unchanged).

Client (`client/scripts/…`, Vitest):
- M1: `arena-model.test.ts`'s layout list is the kit layouts present (six after slice 7). Every layout: the model fits the boxes, and a
  recompose reproduces the committed JSON (`spawns` included). The "floor covers the room" test compares the floor's
  bounds with the layout's own `floor.from`/`floor.to` instead of the fixed `[-20, 20, -28, 28]`.
- M1b: `client/src/game/movement.test.ts`'s wall-flush test (`for name of ["crypt", "courtyard"]`) loops over all six
  kit arenas.
- M2: `models.test.ts` ships `arenas/{crucible,crossroads,monolith,split}.glb`. `kit-tint.test.ts` checks the four pooled
  arenas plus the crypt and the courtyard.
- M3: `arena-map.mjs` on the crypt prints as today (29 rows, `S` on rows ±20, column x = 0). On `crucible.json` it
  prints 37 rows of 37 columns, with `#` on the first and last rows and `S` at both spawns' row and column.
- M4: `npm run build` typechecks with `Arena.spawns`.

Manual (the user, after merge): duels in each map, and each spawn faces the opponent.

## Edge cases

- An arena JSON missing `spawns` fails at `crypt()`/… load (`expect`) and in the tests, never at match time.
- Rejoin in the middle of a duel: spawns come from the duel's stored arena, not a re-draw.
- Old `duels.arena` rows `crypt`/`courtyard` still display (names are stored strings).
- A platform's top is reachable by its ramp or by a jump (0.9 m < ≈ 1.06 m jump), as in the crypt.

## Affected files

`shared/src/arena.rs`, `shared/src/protocol.rs` (golden JSON), `shared/arenas/*.json` (regenerated, 4 new),
`client/assets-src/arenas/*.layout.json` (crypt/courtyard `spawns`, 4 new), `client/public/models/arenas/*.glb` (4 new),
`client/scripts/compose-arena.mjs`, `client/scripts/arena-map.mjs`, `client/scripts/arena-model.test.ts`,
`client/scripts/models.test.ts`, `client/scripts/kit-tint.test.ts`, `client/src/net/protocol.ts`,
`client/src/game/movement.test.ts`,
`server/src/game/duel/mod.rs` (+ tests), `docs/game-design.md`, `client/assets-src/CREDITS.md`, `CLAUDE.md`, `AGENTS.md`,
`GLOSSARY.md` (**Spawn**, done), this plan.

## Slices

1. **Spawns in the data**: `Arena.spawns` (shared + client mirror, required), compose copies the layout's `spawns`,
   crypt/courtyard layouts and the placeholder get them, regenerated files and fixtures: A5, A3 for the crypt and the courtyard.
2. **Spawns used by the server**: `spawn(arena, side)` + `spawn_yaw`, both call sites: S1, S2.
3. **Room-relative guards, map tool, client tests**: the existing pooled-arena guards are renamed and re-targeted to a
   new `kit_arenas()` (crypt + courtyard here, extended per map in slices 4–7), the room derived from the bounds (still
   green); D9 with the M3 crypt case, M1
   floor-from-layout, M1b loop over the layouts present.
4. **Crucible**: layout, `optimize:models`, `crucible()`, added to `kit_arenas()` (not yet the pool): A2, A4 and the
   client per-layout tests red → green; pieces adjusted until the guards pass. M3 crucible case.
5. **Crossroads**, as slice 4.
6. **Monolith**, as slice 4.
7. **Split**, as slice 4. Then **the pool switch**: `pool()` = the four (A1 replaces P1, red → green). Server match tests that assume a
   crypt/courtyard pool (`server/src/game/tests.rs` `s1_pick…` ≈ l.2451 and the `with_pool(arena::pool())` tests) get an
   explicit `vec![crypt(), courtyard()]`, so they still test `pick` on two arenas (`pick` needs no change for four); M1's layout list, M2 (models
   and kit-tint lists); the final maps pasted here.
8. **Docs** (D10).
