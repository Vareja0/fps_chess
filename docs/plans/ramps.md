# Plan: ramps — sloped surfaces in the shared movement step

Issue: #37. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Ramp**, **Cover**, **Arena**, **Motion state**, **Trait**),
[ADR-0002](../adr/0002-threejs-client-with-hand-mirrored-protocol.md), [ADR-0007](../adr/0007-stateful-shared-movement-step.md),
plans [arena](arena.md) (collision D3, hitscan D4/D5), [traits](traits.md) (D5, D6 blink), [crypt-arena](crypt-arena.md)
(layout, generator). Qn = the grilling questions of #37 (all answered "yes" to the recommendation).

## Goal

Duelists walk up and down ramps onto the crypt's raised platforms without jumping, identically on the server and in
prediction; ramps block movement from their high end and from their sides where the surface is more than `STEP_UP`
above the feet (the low ≈ 1.5 m of a side can be stepped onto, like a real ramp), and shots and tracers stop at their sloped surface.

## Out of scope

Speed changes on slopes, a maximum walkable slope (only the kit ramp exists: its collision slope is atan(0.9 / 4) ≈ 12.7°), step-up onto boxes (platforms
and cover still need a jump), stairs, ramps in the placeholder arena, other slopes than the kit ramp.

## Decisions

| # | Decision |
| --- | --- |
| D1 | **Shape** (Q1): `shared::arena::Ramp { min: [f32; 3], max: [f32; 3], rise: Rise }`, `Rise { PosX, NegX, PosZ, NegZ }` (serde `pos_x`, `neg_x`, `pos_z`, `neg_z`): a wedge filling the box below a plane that is at `min.y` along the low end and `max.y` along the high end (the high end is the `max` side of the axis for `Pos*`, the `min` side for `Neg*`). `Ramp::surface(x, z) -> f32` = `min.y + (max.y − min.y) × t`, `t` = the clamped (0..1) fraction from the low end. `Arena` gains `ramps: Vec<Ramp>` with `#[serde(default)]` (`placeholder()` has none). TS mirror in `protocol.ts`: `Ramp { min, max, rise: "pos_x" \| "neg_x" \| "pos_z" \| "neg_z" }`, `Arena.ramps`. |
| D2 | **Height under a body**: `ramp_height(feet, ramp) -> Option<f32>`: when the body's x/z footprint (`feet ± BODY_HALF`) strictly overlaps the ramp's footprint, the highest surface point over the overlap (the surface at the overlap's edge nearest the high end), else `None`. A body **overlaps a ramp** when that height exists, `feet.y < height` and `feet.y + BODY_HEIGHT > min.y`. A body exactly at `height` does not overlap; it is supported by the lift, the landing or the snap of D4, which set `pos.y = height` exactly. |
| D3 | **Collision height** (Q2): the layout's ramp placement sets `"ramp": { "top": 0.9 }`; the generated ramp spans `min.y = 0` to `max.y = top` (the platform height), so the ramp's high end meets the platform top with no step. The visual surface (0.08–0.80 m) differs by ≤ 0.1 m; accepted. |
| D4 | **Movement** (Q3), in the step's per-axis loop (MF-D2, arena D3), **before** the boxes of each axis (found in slice 2: checked after, a body a hair below the platform top as it leaves the ramp was blocked by the platform's edge; lifted first, it is level with the platform when the boxes are checked): `STEP_UP = 0.35` m. **x/z axis**: for each ramp the moved body overlaps: if `height − feet.y ≤ STEP_UP` → lift: `pos.y = height`, and only if `vel.y ≤ 0` also `vel.y = 0` and `landed = true` (a rising body, e.g. a jump tick, is raised but never lands, so the knight's air jump and the sprint's ground rule are unaffected); the horizontal move stands; else push back on that axis like a box and zero that velocity. **y axis**: for each ramp the body overlaps after the vertical move, if `vel.y ≤ 0`: `pos.y = height`, `vel.y = 0`, `landed = true`. **Snap down** (after all axes): if the tick started on the ground, `input.jump` is false, nothing landed, and `vel.y ≤ 0`: the highest of the ramp heights under the body and the floor (y = 0) with `feet.y − STEP_UP ≤ height ≤ feet.y` (if any; the floor was added in slice 2 so that walking off a ramp's low end, a few cm up, lands at once instead of a tick in the air; as a side effect walking off any box up to `STEP_UP` tall lands on the floor the same tick instead of a short fall — accepted, tested) → `pos.y = height`, `vel.y = 0`, `landed = true`. Ramps never lift or snap a body onto **boxes** (step-up is ramps-only). No speed change on slopes. Accepted: a body stands on the highest ramp point under its footprint, so on a slope it hovers ≤ 0.09 m over the surface at its centre; a lift never re-checks boxes above (no ceilings exist over ramps). |
| D5 | **Step signature**: `step(state, input, dt, boxes, trait, ramps: &[Ramp])` (TS `step(state, input, dt, boxes, trait = null, ramps = [])`); every caller passes the arena's ramps. The test-local 4-argument `step` helpers keep passing none. |
| D6 | **Traits** (Q5): dashes, the charge and the sprint use the per-axis movement and so climb/descend ramps by D4 (a 20 m/s dash on the kit ramp rises ≈ 0.15 m per tick < `STEP_UP`). **Blink**: each sweep sample keeps a running feet height: if the body there overlaps a box → stop; else if it overlaps a ramp → if `height − running_y ≤ STEP_UP` the running height becomes `height`, else stop; a sample over no ramp keeps the running height (a blink off a ramp's end keeps its height, then falls or snaps on the step's normal rules). The blink ends at the last accepted sample with its running height. |
| D7 | **Shots** (Q4): `ray_ramp(origin, dir, &Ramp) -> Option<f32>`: the wedge is the box intersected with the half-space below the slope plane `g(p) = p.y − surface_plane(p) ≤ 0` (`surface_plane` is the unclamped linear surface). As `ray_box`: `[lo, hi]` starts `[0, ∞)` and each box slab narrows it; for the plane, `g(o + t d) = g(o) + t k`: if `|k| < 1e-9` → miss when `g(o) > 0`, else no constraint; if `k > 0` → `hi = min(hi, −g(o)/k)`; if `k < 0` → `lo = max(lo, −g(o)/k)`. Hit iff `lo ≤ hi`, at `lo` (a ray starting inside → 0). A steep ray entering through the slope is the plane constraint setting `lo`. `obstacle_distance(origin, dir, boxes, ramps)` includes ramps; `Combat::tick(.., boxes, ramps)`. Mirror: `client/src/game/arena.ts` `rayRamp`, `ownTracerLength(origin, dir, boxes, ramps = [])`. CLAUDE.md's mirror line gains `ray_ramp` ↔ `rayRamp`. |
| D8 | **Wiring**: the server's `Duel` passes `arena.ramps` to `step` and `Combat::tick`; the duel `PhaseView` already carries the `Arena` (ramps included). The client: `predictor.setArena(boxes, ramps = [])`, `duelRamps` next to `duelBoxes` in `main.ts` for own tracers. |
| D9 | **Generator** (crypt-arena D4): a layout piece with `"ramp": { "top": h }` becomes a `Ramp` (footprint from the rotated bounds, `min.y = 0`, `max.y = h`, `rise` from the rotation; the kit ramp rises toward −z in its own frame: rot 0 → `neg_z`, 90 → `neg_x`, 180 → `pos_z`, 270 → `pos_x`) in `shared/arenas/<name>.json` `ramps`, in layout order, and **not** a box. Its node is still `solid_NN`. The placeholder fixture is unchanged (`ramps` defaults to empty; the fixture test compares `Arena` values, and `write_placeholder_fixture` would now add `"ramps": []`). |
| D10 | **Layout** (Q6; superseded by plan [crypt-layout](crypt-layout.md) D4: two ramps): two point-symmetric pairs of `Rampa_Pedra_4m`, each leading up to a platform from the room's inner side (the flank sides hold high cover): `(10, 0, 20)` rot 270 (x 8–12, rises +x into the platform at x 11.97–16.03) with its mirror `(−10, 0, −20)` rot 90, and `(−10, 0, 20)` rot 90 (rises −x into the platform at −16.03..−11.97) with `(10, 0, −20)` rot 270. |
| D11 | **Docs**: `docs/game-design.md` (crypt: ramps to the platforms), CLAUDE.md (mirror line), ADR-0007 addendum (step gains ramps), CREDITS (the ramp is placed). |

## Expected behaviours (test cases)

Shared (`shared/src/arena.rs`, `shared/src/movement.rs`, mirrored in `client/src/game/movement.test.ts`), a test ramp
`R = { min: [-1, 0, -2], max: [1, 0.9, 2], rise: NegZ }` (high end at z = −2), dt = 1/30:

- A1. `R.surface(0, 2) = 0`, `surface(0, -2) = 0.9`, `surface(0, 0) = 0.45`; clamped outside.
- A2. `Arena` JSON without `ramps` parses (empty); with ramps round-trips.
- M1. Walking up: from rest at (0, 0, 3) facing −z, forward held, with a platform box `[-1, 0, -6]..[1, 0.9, -2]` →
  climbs staying `on_ground`; on every tick where the body is over the ramp, `y = surface(0, max(z − 0.4, −2))` within
  1e-3; ends standing at y = 0.9 on the platform once z < −2.4.
- M2. Walking down: from (0, 0.9, −2.5) on the platform facing +z, forward held → descends with `on_ground` every tick
  (the rear-edge snap path), `y = surface(0, max(z − 0.4, −2))` within 1e-3 while over the ramp, y = 0 past z = 2.4.
- M3. Blocked by the high end (no platform box): from (0, 0, −3) on the floor facing +z → stops with z ≤ −2.4 + 1e-3
  and ≥ −2.4 − 1e-3, vel.z = 0, y = 0 (0.9 > STEP_UP).
- M4. Blocked by a side: from (3, 0, −1.5) walking −x (height under the body there = surface at z = −1.9 = 0.8775) →
  stops at x = 1.4 (± 1e-3), y = 0.
- M5. Landing: falling from (0, 2, 0) → lands at y = surface(0, −0.4) = 0.54 (± 1e-3), `on_ground`.
- M6. A jump on a ramp leaves it (no snap while `jump`).
- M7. No step-up onto boxes: walking into a 0.3 m box is still blocked.
- M8. Dash up: a queen dash from (0, 0, 3) facing −z climbs the ramp (y > 0 during, ends on it or beyond).
- M10. Side entry low: from (3, 0, 1.5) walking −x (height under the body = surface at z = 1.1 = 0.2025 ≤ STEP_UP) →
  lifted onto the ramp, `on_ground`, x keeps decreasing.
- M11. Walking off a high side: from (0.5, 0.8775, −1.5) on the ramp walking +x → once past x = 1.4 nothing is under
  the body: no snap (the floor is 0.88 m below, > STEP_UP), `on_ground` false, y falls.
- M12. A knight's air jump while rising over a ramp never lands (`air_jump_used` stays true until a real landing).
- M9. Blink up: a king blink from (0, 0, 2.5) facing −z ends at z = −1.5, y = surface(0, −1.9) = 0.8775 (± 1e-3: the
  tick's vertical move then sinks it into the ramp and the y-axis landing of D4 restores that height); a blink from (0, 0, −5) facing +z (no platform) stops with z ≤ −2.4 + 1e-3,
  y = 0.

Combat (`server/src/game/duel/combat.rs`, mirrored in `client/src/game/arena.test.ts`):
- H1. `ray_ramp`: a level ray at y = 0.3 along −z from z = 5 enters at the slope where `surface = 0.3` (z = 0.667,
  distance 4.333); a level ray at y = 1.0 misses; a ray from inside → 0; a ray from the high end's back side
  (z = −5, y = 0.5, +z) enters at the vertical face (distance 3); a straight-down ray from (0, 2, 0) enters the slope at
  y = 0.45 (distance 1.55).
- H2. A shot whose line passes below the slope over the ramp is blocked; one over it hits the target.
- H3. `ownTracerLength` stops at a ramp.

Generator / arena (`client/scripts/arena-model.test.ts`, `shared/src/arena.rs`):
- G1. `crypt()` has 4 ramps, point-symmetric (mirror flips the rise), each touching a platform box at its high end
  (high-end face coordinate equals the platform's near face within 0.05 m) with `max.y` = the platform top; no ramp
  footprint overlaps any box other than its platform by more than 0.05 m.
- G2. The shipped model: every solid's bounds equal its box within 0.02 m; for a ramp, its x, z and min y within 0.02 m
  and its max y within 0.1 m of the ramp's `max.y` (D3); recomposing reproduces the committed JSON.
- G3. Spawns still clear and in sight.

Server (`server/src/game/duel/tests.rs`): S1. a duelist walking up a crypt ramp ends on its platform (`pos.y` ≈ 0.9).

## Edge cases

- Standing on the boundary between ramp and platform: the box supports (landing on box top) and the ramp's height
  equals it; no jitter (snap only when nothing else landed).
- Walking off the ramp's side at height: no ramp under the body → falls (snap only within 0.35 m and only onto
  ramps).
- Two ramps under one body: the highest height wins.
- Enemy interpolation on ramps is unchanged (positions come from the server).

## Affected files

`shared/src/arena.rs`, `shared/src/movement.rs`, `server/src/game/duel/{mod,combat}.rs`, `client/src/net/protocol.ts`,
`client/src/game/{movement,arena,prediction}.ts` (+ tests), `client/src/main.ts`, `client/scripts/compose-arena.mjs`,
`client/assets-src/arenas/crypt.layout.json`, `shared/arenas/crypt.json`, `client/public/models/arenas/crypt.glb`,
`client/scripts/arena-model.test.ts` (crypt fit: ramp solids checked against `ramps`; recompose test), `client/assets-src/CREDITS.md`
(the ramp row: now placed), docs.

## Slices

Rule: every behaviour slice changes the Rust code and its TS mirror together, with mirrored tests.

1. Data: `Ramp`, `Rise`, `surface`, `Arena.ramps` (A1, A2) + TS types.
2. Movement: `ramp_height`, step signature + walk up / blocked / land / snap (M1–M7), mirrored. Every `step` caller
   is updated in this slice so the build stays green: the server `Duel` passes `self.arena.ramps`, the client
   `Predictor.setArena(boxes, ramps = [])` stores and passes them, `main.ts` passes the duel arena's ramps.
3. Traits on ramps: dash (M8, passes by D4) and blink sweep (M9), mirrored.
4. Shots: `ray_ramp`, `obstacle_distance` with ramps (H1–H3), mirrored; `Combat::tick` gets the ramps from `Duel`;
   `main.ts` keeps `duelRamps` for own tracers.
5. Generator: ramp placements → `ramps` (D9), G2 on a synthetic two-piece layout.
6. Crypt layout ramps + regenerated model (G1–G3), server walk-up test (S1).
7. Docs (incl. the glossary's **Arena model**: a ramp's top may differ ≤ 0.1 m from its collision slope).
