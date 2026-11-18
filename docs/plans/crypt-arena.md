# Plan: the crypt arena from the kit models

Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Arena**, **Cover**, **Arena model**), plans [arena](arena.md) (collision,
D1 rules), [arena-model](arena-model.md) (loading, fit checks). Decisions from the grilling of this request (Q1–Q7,
all "yes" to the recommendation).

## Goal

Every duel is fought in **crypt**: a 40 × 56 m courtyard built from the user's modular kit (brick walls, iron fences,
gothic gates and pillars, statues, high and low covers, raised platforms, chain barriers, spectral braziers, a chess
floor), drawn toon-shaded in the kit's own colours, with collision boxes that come from the placed pieces.

## Out of scope

Ramps and slopes (movement only knows boxes; follow-up); shots passing through fence or chain gaps; brazier lights;
a map pool (#27); removing the old placeholder layout (kept: tests and its model use it).

## Decisions

| # | Decision |
| --- | --- |
| D1 | **Layout** (Q1; the interior is superseded by plan [crypt-layout](crypt-layout.md)): `client/assets-src/arenas/crypt.layout.json`, hand-authored data: `pieces` = `{ piece, pos, rot }` (kit file name, feet position, Y rotation in degrees, multiples of 90 only); `floor` = a tile piece repeated over the room with its top at y = 0; `bounds` = invisible boxes. Point-symmetric: every piece at (x, z) rot r has a partner at (−x, −z) rot r + 180. Room x ∈ [−20, 20], z ∈ [−28, 28]; brick walls on the long sides, iron fences with a gate in the middle on the short sides, gothic pillars in the corners; interior: rook and pawn statues, gothic pillars, high and low covers, four raised platforms (0.9 m, jumpable), chain barriers, braziers. The line x = 0 between the spawns stays clear at eye height. |
| D2 | **Ramps** (Q2): not placed. |
| D3 | **Collision** (Q3): one box per placement from the piece's bounds rotated and translated (exact for 90° steps), in layout order, then the `bounds` boxes. Everything blocks movement and shots. The `bounds` are 30 m tall walls just outside the room's inner faces, so a knight double-jumping from a platform (≈ 3.0 m) cannot leave over the 2.9 m brick walls; a shot over a wall ends at them. |
| D4 | **Single source** (Q5): `client/scripts/compose-arena.mjs <layout> <out.glb> <boxes.json>` builds the model (root nodes `floor` and `solid_NN` sharing each piece's meshes; floor tiles baked into one mesh per material) and writes `shared/arenas/<name>.json` (`{ name, boxes }`). `npm run optimize:models` composes every `assets-src/arenas/*.layout.json` first into an ignored temp `.arena-<name>.glb`, then ships it like any model as `public/models/arenas/<name>.glb`. The Rust server loads the boxes with `include_str!` (`shared::arena::crypt()`). |
| D5 | **Use** (Q6): `Duel` fights in `crypt()`; the client loads `arenas/crypt.glb` by name (arena-model D9), box blockout while it loads. |
| D6 | **Look** (Q4): materials keep their authored base colour as a toon material (outlined); emissive materials (the spectral flame) become unlit in their emissive colour, never outlined. The placeholder model's role names (`floor`, `wall`, `cover`, `trim`, `seam`) still map to the role palette; any other material name now uses its own colour (was: the cover colour). |
| D7 | **Credits** (Q7): the kit is the project owner's own work, under the project's licence. |

## Expected behaviours (tests)

- R1 (`shared/src/arena.rs`): `crypt()` parses; its boxes are point-symmetric (each has a mirror within 1e-3); the four
  bounds enclose x ∈ [−20, 20], z ∈ [−28, 28] up to ≥ 30 m; both spawns are clear of every box and see each other at
  eye height.
- M-crypt (`client/scripts/arena-model.test.ts`, shipped `arenas/crypt.glb`): root nodes are `floor` + one `solid_NN`
  per layout piece; each solid's bounds equal box NN within 0.02 m; the floor's top is y = 0 ± 0.02 and covers the room;
  `shared/arenas/crypt.json` has pieces + bounds boxes; recomposing the layout reproduces the committed boxes exactly.
- C (`client/src/render/meshes.test.ts`): a non-role material keeps its colour as a toon material; an emissive one
  becomes unlit in its emissive colour with outlines off.
- S (`server`): a duel's arena is `crypt`.
