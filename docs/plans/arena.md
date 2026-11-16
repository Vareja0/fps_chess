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

Arena variety / per-square arenas (deferred in docs/game-design.md); a modelled (.glb) arena (done in #28, [arena-model](arena-model.md)); crouch; lag
compensation (#11); destructible cover.

## Decisions

| # | Decision |
| --- | --- |
| D1 | **Layout** (Q1, _tuning_), point-symmetric (x, z) → (−x, −z). Interior x ∈ [−20, 20], z ∈ [−28, 28], floor at y = 0. Boxes as (centre; size): walls N (0, 2, 28.5; 42 × 4 × 1), S (0, 2, −28.5; 42 × 4 × 1), E (20.5, 2, 0; 1 × 4 × 56), W (−20.5, 2, 0; 1 × 4 × 56); pillars (−6, 2, 8; 2 × 4 × 2) and (6, 2, −8; 2 × 4 × 2); mid walls (4, 1.25, 3; 6 × 2.5 × 1) and (−4, 1.25, −3; 6 × 2.5 × 1); low covers (±12, 0.6, ±16; 2 × 1.2 × 2) (all four sign combinations). Spawns unchanged: white (0, 0, −20) yaw π, black (0, 0, 20) yaw 0; the line between them stays clear (existing pistol-at-40-m tests keep holding). |
| D2 | **Data** (Q2): `shared/src/arena.rs`: `Aabb { min: [f32;3], max: [f32;3] }` (serde), `Arena { name: String, boxes: Vec<Aabb> }`, `fn placeholder() -> Arena` building D1 (walls + cover). `PhaseView::Duel.arena` changes from `String` to `Arena` (TS mirror: `{ name, boxes: { min, max }[] }`); the client keeps no copy of the layout. |
| D3 | **Collision** (Q3) in the shared step (MF-D2, mirrored in TS, ADR-0007): `step(state, input, dt, boxes: &[Aabb])`. The duelist is an AABB of half-width `BODY_HALF = 0.4` on x and z and height `BODY_HEIGHT = 1.8` from its feet (both defined once in `shared/src/arena.rs`; the server's hitbox cylinder uses the same radius and height; the AABB body vs cylinder hitbox mismatch at corners is accepted). Steps (1)–(3) unchanged. (4) Gravity **always** applies (`vel.y -= GRAVITY × dt`, also on the ground), so walking off cover makes you fall. (5)–(7) replaced by per-axis moves in the order **x, z, y**: move along the axis by `vel × dt`; for every box that overlaps the moved body (strict overlap on all three axes), push the body back to that box's face on the side it came from (from the sign of that axis' velocity) and set that velocity component to 0; boxes are tested in list order, each against the position already pushed back. On y: pushed up onto a box top or the floor (y = 0) → `on_ground = true`; pushed down from a ceiling → `vel.y = 0`; otherwise `on_ground = false`. The ±30 clamp (`ARENA_HALF_SIZE`) is removed; with no boxes the floor still holds. |
| D4 | **Hitscan** (Q4): `hits` becomes `hit_distance(from, dir, target) -> Option<f32>` (distance along the ray to the target's hitbox, as today's slab test); `ray_box(origin, dir, &Aabb) -> Option<f32>`. A shot hits only if the target's distance is less than every box's distance and the floor's (ray vs the plane y = 0). |
| D5 | **Tracer length** (Q4): `ShotEvent` gains `length: f32` = distance to what the shot met first (target, a box, or the floor), or `MAX_SHOT_RANGE = 100` m if nothing (e.g. over the walls). The client draws every tracer (own and enemy) to `length`; own tracers are drawn when fired with the predicted length to the arena (client-side ray vs boxes and floor, ignoring the enemy: `ownTracerLength` in `client/src/game/arena.ts`, a hand mirror of the server's `ray_box`, listed in CLAUDE.md's mirror line). |
| D6 | **Client view** (Q5): in first person the board (tiles, model frame), pieces and highlights are hidden and the arena group shown; leaving first person reverses it. The arena group is built from the duel phase's boxes on duel start (`scene.setArena(arena)`), cached by arena name. `scene.setArena` and `predictor.setArena` are idempotent (re-sent duel states on pause, resume and rejoin rebuild nothing and reset no prediction); the predictor's arena is set before the first step or reconcile of a duel. |
| D7 | **Look** (Q6): floor 40 × 56 plane in `#5E8A45` (darker than the dark squares), walls `#5B3A29` (frame), inner cover blocks (pillars, mid walls, low covers) `#C8A16B` (light wood); toon materials, all outlined. |
| D8 | Client prediction gets the boxes on duel start (`predictor.setArena(boxes)`) and passes them to `step`; the server's duel holds `placeholder()` boxes for movement and hitscan. |

## Expected behaviours (test cases)

Shared (`shared/src/arena.rs`, `movement.rs`; movement cases mirrored in `client/src/game/movement.test.ts`), dt = 1/30:

- A1. `placeholder()`: 4 walls + 8 inner cover blocks (12 boxes, all **cover** in the glossary sense); point-symmetric (each box has a mirror box); both spawns inside the interior and not inside any box; the segment between the spawns' eyes meets no box.
- C1. Walking into a wall (`placeholder()` boxes): from rest at (0, 0, 27), yaw π, forward held → reaches the wall on tick 4 and stops at pos z = 27.6 (± 1e-4), vel.z = 0, no penetration on later ticks.
- C2. Sliding along a wall (`placeholder()`): from (19.6, 0, 0) with vel (8, 0, 8), input +x and +z held (yaw 0, strafe right + backward) → x stays 19.6, vel.x = 0, z keeps increasing.
- C3. Standing on cover (`placeholder()`): at rest on the low cover at (12, 1.2, 16), on_ground, no input for 10 ticks → y = 1.2, on_ground.
- C4. Walking off cover: from (12, 1.2, 16) on that cover, moving +x (strafe right, yaw 0) → once the body clears x = 13.4, on_ground false and y decreases, landing on the floor later.
- C5. Low cover can't be jumped onto: from (12, 0, 18), yaw 0, forward held (towards −z, into the cover at z 15–17) with a jump frame at tick 1 and every time on the ground, for 60 ticks → y never ends ≥ 1.2 while over the cover, body never overlaps it.
- C6. Ceiling (hand-built box min (−2, 2.5, −2), max (2, 3, 2)): a jump from (0, 0, 0) → on the tick the head would pass 2.5, y = 0.7 and vel.y = 0; it then falls back.
- C7. Existing movement cases M1–M7, M9, M10 unchanged with no boxes; M8 (walls) replaced by C1.
- C8. Gravity on the ground keeps y at 0 and on_ground true.

Combat (`server/src/game/duel/combat.rs`):

- H1. `hit_distance`: straight shot at 40 m → ≈ 40 − 0.4 (front of the cylinder); miss → None.
- H2. `ray_box`: a ray through a box returns the entry distance; parallel/away → None.
- H3. Cover blocks (hand-built box min (−1, 0, −1), max (1, 3, 1)): shooter at (0, 0, −20), target at (0, 0, 20), aimed at the target's chest → no hit, damage 0, `length` ≈ 19 (eye to the box's near face); without the box → hit, `length` ≈ 39.6. A shot aimed at the floor → `length` = distance to y = 0.

Server duel / match:

- G1. Black (spawn z = 20, facing −z) holds backward (move_z −1) for 60 ticks → snapshots never show z > 27.6 (± 1e-4) and the last shows 27.6.
- G2. The duel phase's `arena` is the placeholder (12 boxes, name "placeholder"); `ShotEvent.length` present.
- G3. Existing duel tests still pass (spawns and the clear centre line unchanged).

Client (Vitest):

- V1. Prediction with boxes: `Predictor.setArena(boxes)` then walking into a box stops like the server (same numbers as C1).
- V2. `ownTracerLength(eye, dir, boxes)` → distance to the first box or the floor, or 100 (same cases as H2/H3 without the target).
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

Each slice: tests first, all suites, clippy/fmt, `npm run build`, commit.

1. **Arena data**: `arena.rs` (`Aabb`, `Arena`, `placeholder()`, `BODY_HALF`, `BODY_HEIGHT`) + A1.
2. **Collision, Rust and TS together** (CLAUDE.md: mirrored files change together): `step(…, boxes)`, always-on gravity, per-axis resolution, `ARENA_HALF_SIZE` removed, in `movement.rs` and `movement.ts` (+ tests C1–C8 on both sides). Callers pass the placeholder boxes on the server (`&placeholder().boxes`) and an empty list on the client until slice 5 (the client briefly predicts without walls: accepted).
3. **Combat**: `hit_distance`, `ray_box`, floor, blocked shots, shot length: H1–H3.
4. **Protocol + server wiring**: `PhaseView::Duel.arena: Arena` and `ShotEvent.length` in `protocol.rs` and `protocol.ts` together; fixtures updated (`protocol.rs` golden JSON, `server/src/game/tests.rs` duel phase literals, `selection.test.ts`, `clientMatch.test.ts`); the duel uses its arena for hitscan and lengths: G1–G3.
5. **Client**: `predictor.setArena`, `ownTracerLength` (`client/src/game/arena.ts`), arena rendering, board hidden in first person, tracer lengths: V1, V2 (manual checks).
6. **Docs**: game-design Arena section, architecture, CLAUDE.md mirror line (`ray_box` ↔ `arena.ts`), ADR-0007 consequence line (step takes `boxes`, gravity always applies, `ARENA_HALF_SIZE` removed).
