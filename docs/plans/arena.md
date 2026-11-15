# Plan: duel arena with collision and cover

Issue: #9. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Arena**, **Cover**, **Duel**, **Duelist**, **Motion state**,
**Shot**, **Hit**), [ADR-0001](../adr/0001-authoritative-rust-server-fixed-tick.md), [ADR-0002](../adr/0002-threejs-client-with-hand-mirrored-protocol.md),
[ADR-0007](../adr/0007-stateful-shared-movement-step.md), plans [movement-feel](movement-feel.md) (MF-), [weapons](weapons.md) (W-),
[cartoon-look](cartoon-look.md).

## Goal

Duels happen in one small enclosed arena with cover instead of on the open chessboard: the server and the
client's prediction collide duelists with the arena, cover blocks shots, tracers stop at cover, and the client
draws the arena (and hides the board) while in first person.

## Out of scope

Arena variety / per-square arenas (deferred in docs/game-design.md); a modelled (.glb) arena; crouch; lag
compensation (#11); destructible cover.

## Decisions

| # | Decision |
| --- | --- |
| D1 | **Layout** (Q1, _tuning_), point-symmetric (x, z) → (−x, −z). Interior x ∈ [−20, 20], z ∈ [−28, 28], floor at y = 0. Boxes as (centre; size): walls N (0, 2, 28.5; 42 × 4 × 1), S (0, 2, −28.5; 42 × 4 × 1), E (20.5, 2, 0; 1 × 4 × 56), W (−20.5, 2, 0; 1 × 4 × 56); pillars (−6, 2, 8; 2 × 4 × 2) and (6, 2, −8; 2 × 4 × 2); mid walls (4, 1.25, 3; 6 × 2.5 × 1) and (−4, 1.25, −3; 6 × 2.5 × 1); low covers (±12, 0.6, ±16; 2 × 1.2 × 2) (all four sign combinations). Spawns unchanged: white (0, 0, −20) yaw π, black (0, 0, 20) yaw 0; the line between them stays clear (existing pistol-at-40-m tests keep holding). |
| D2 | **Data** (Q2): `shared/src/arena.rs`: `Aabb { min: [f32;3], max: [f32;3] }` (serde), `Arena { name: String, boxes: Vec<Aabb> }`, `fn placeholder() -> Arena` building D1 (walls + cover). `PhaseView::Duel.arena` changes from `String` to `Arena` (TS mirror: `{ name, boxes: { min, max }[] }`); the client keeps no copy of the layout. |
| D3 | **Collision** (Q3) in the shared step (MF-D2, mirrored in TS, ADR-0007): `step(state, input, dt, boxes: &[Aabb])`. The duelist is an AABB of half-width `BODY_HALF = 0.4` on x and z and height `BODY_HEIGHT = 1.8` from its feet. Steps (1)–(3) unchanged. (4) Gravity **always** applies (`vel.y -= GRAVITY × dt`, also on the ground), so walking off cover makes you fall. (5)–(7) replaced by per-axis moves in the order **x, z, y**: move along the axis by `vel × dt`; for every box that overlaps the moved body (strict overlap on all three axes), push the body back to that box's face on the side it came from and set that velocity component to 0. On y: pushed up onto a box top or the floor (y = 0) → `on_ground = true`; pushed down from a ceiling → `vel.y = 0`; otherwise `on_ground = false`. The ±30 clamp (`ARENA_HALF_SIZE`) is removed; with no boxes the floor still holds. |
| D4 | **Hitscan** (Q4): `hits` becomes `hit_distance(from, dir, target) -> Option<f32>` (distance along the ray to the target's hitbox, as today's slab test); `ray_box(origin, dir, &Aabb) -> Option<f32>`. A shot hits only if the target's distance is less than every box's distance. |
| D5 | **Tracer length** (Q4): `ShotEvent` gains `length: f32` = distance to what the shot met first (target or cover), or `MAX_SHOT_RANGE = 100` m if nothing. The client draws every tracer (own and enemy) to `length`; own tracers are drawn when fired with the predicted length to the arena (client-side ray vs boxes, ignoring the enemy). |
| D6 | **Client view** (Q5): in first person the board (tiles, model frame), pieces and highlights are hidden and the arena group shown; leaving first person reverses it. The arena group is built from the duel phase's boxes on duel start (`scene.setArena(arena)`), cached by arena name. |
| D7 | **Look** (Q6): floor 40 × 56 plane in `#5E8A45` (darker than the dark squares), walls `#5B3A29` (frame), cover `#C8A16B` (light wood); toon materials with outlines; walls not outlined on their inner faces only if it looks noisy (default: outlined). |
| D8 | Client prediction gets the boxes on duel start (`predictor.setArena(boxes)`) and passes them to `step`; the server's duel holds `placeholder()` boxes for movement and hitscan. |

## Expected behaviours (test cases)

Shared (`shared/src/arena.rs`, `movement.rs`; movement cases mirrored in `client/src/game/movement.test.ts`), dt = 1/30:

- A1. `placeholder()`: 4 walls + 8 cover boxes; point-symmetric (each box has a mirror box); both spawns inside the interior and not inside any box; the segment between the spawns' eyes meets no box.
- C1. Walking into a wall: from (0, 0, 27) moving +z at 8 m/s → stops with the body's front at z = 28 (pos z = 27.6), vel.z = 0, no penetration on later ticks.
- C2. Sliding along a wall: moving diagonally into the east wall keeps the z component (x stopped, z continues).
- C3. Standing on cover: a duelist placed on a low cover top (y = 1.2, inside its x/z footprint) stays on the ground (y = 1.2, on_ground) with no input.
- C4. Walking off cover: from that top moving outwards → after leaving the footprint, on_ground becomes false and y decreases.
- C5. Low cover can't be jumped onto: walking into it while jumping from the floor never ends on top (apex 0.95 < 1.2).
- C6. Ceiling: a jump under a box whose bottom is 2.5 m above the floor (body top 1.8 → hits at y 0.7) stops rising: vel.y = 0 when the head meets the bottom.
- C7. Existing movement cases M1–M7, M9, M10 unchanged with no boxes; M8 (walls) replaced by C1.
- C8. Gravity on the ground keeps y at 0 and on_ground true.

Combat (`server/src/game/duel/combat.rs`):

- H1. `hit_distance`: straight shot at 40 m → ≈ 40 − 0.4 (front of the cylinder); miss → None.
- H2. `ray_box`: a ray through a box returns the entry distance; parallel/away → None.
- H3. Cover blocks: shooter at (0, 0, −20), target at (0, 0, 20), a box between → no hit, damage 0, `length` = distance to the box; without the box → hit, `length` ≈ hit distance.

Server duel / match:

- G1. A duelist walking into the north wall stops at z = 27.6 (snapshot), never beyond.
- G2. The duel phase's `arena` is the placeholder (12 boxes, name "placeholder"); `ShotEvent.length` present.
- G3. Existing duel tests still pass (spawns and the clear centre line unchanged).

Client (Vitest):

- V1. Prediction with boxes: `Predictor.setArena(boxes)` then walking into a box stops like the server (same numbers as C1).
- V2. `ownTracerLength(eye, dir, boxes)` → distance to the first box, or 100.
- Manual: arena visible in first person, board hidden; board back after the duel; can't walk through walls/cover; shots stop at cover; tracers end at walls.

## Edge cases

- Starting inside a box can't happen (spawns are clear, A1).
- High speed vs thin boxes: max 8 m/s × 1/30 s = 0.27 m per tick < the thinnest box (1 m): no tunnelling.
- Simultaneous x/z contact at corners: resolved axis by axis (x then z), deterministic on both sides.
- A shot from inside cover can't happen (bodies never overlap boxes).
- Rejoin: the duel phase carries the arena; the client rebuilds from it.

## Affected files

- `shared/src/arena.rs` (new), `shared/src/lib.rs`, `shared/src/movement.rs`, `shared/src/protocol.rs` (`PhaseView::Duel.arena: Arena`, `ShotEvent.length`); `client/src/net/protocol.ts`, `client/src/game/movement.ts` (+ tests).
- `server/src/game/duel/mod.rs` (arena boxes, step with boxes, shot length), `duel/combat.rs` (`hit_distance`, `ray_box`, blocked shots), `server/src/game/mod.rs` (`ARENA` string → `Arena`), tests.
- `client/src/game/prediction.ts`, `client/src/render/scene.ts` (`setArena`, hide board in first person), `client/src/render/meshes.ts` (arena meshes), `client/src/main.ts` (tracer lengths, arena on duel start), `client/src/game/clientMatch.ts` (arena in `enterDuel`).
- Docs: `docs/game-design.md` (Arena section: the layout), `docs/architecture/README.md`.

## Implementation order

1. **Arena data**: `arena.rs` + A1.
2. **Collision (Rust)**: step with boxes, always-on gravity, per-axis resolution: C1–C8 (server and client keep compiling: callers pass `&[]` / the TS step gets an optional `boxes = []` parameter until slice 4).
3. **Collision (TS mirror)**: same cases.
4. **Protocol + server**: `arena: Arena`, `ShotEvent.length`, duel uses the placeholder for movement and hitscan, cover blocks shots: H1–H3, G1–G3.
5. **Client**: prediction with boxes, arena rendering, board hidden in first person, tracer lengths: V1, V2 (manual checks).
6. **Docs**.
