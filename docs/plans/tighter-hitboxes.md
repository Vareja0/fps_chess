# Plan: tighter hitboxes — generated from the chess set, elliptical, turning with the duelist

Issue: #52. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Hitbox**, updated: it turns with the duelist; **Lag
compensation**, **View tick**, **Rewind**, **Body animation**), [ADR-0008](../adr/0008-lag-compensation-by-capped-position-rewind.md)
(capped rewind), plans [lag-compensation](lag-compensation.md) D1/D5, [body-animation](body-animation.md) D2,
[duel-view](duel-view.md) D1.
Qn = the grilling questions (all answered "yes"); Rn = plan-review findings.

## Goal

A shot hits what the shooter sees, more closely than today's hand-tuned 2–4 round cylinders per piece:

- the hitbox table is **generated** from `client/public/models/chess-set.glb`, one segment per 0.1 m band, merged only
  where neighbours agree, with no 0.00 gaps;
- each segment is an **elliptical** cylinder (side-to-side and front-to-back radii) that **turns with the duelist's yaw**,
  so the knight is thin side-on and long front-on; the rewind uses the rewound yaw;
- a **debug view** (`?hitboxes`) draws the opponent's hitbox in the duel.

## Out of scope

- Lining the hitbox up with the body animation (Q4; done later in plan [hitbox-pose](hitbox-pose.md), #56): the lean/hop stay cosmetic; the drawn piece may still sit up to
  ≈ 0.3 m outside the hitbox at full lean (body-animation D2, unchanged).
- Hit zones / headshots; per-segment centre offsets (asymmetric bands stay centred on the axis, D3).
- A Settings entry for the debug view (Q6); any wire-protocol change; the uniform movement body (`arena::BODY_HALF`).

## Decisions

| # | Decision |
| --- | --- |
| D1 | **Scope** (Q1): generated finer table, elliptical yaw-turned segments, debug view. Body animation unchanged. |
| D2 | **Shape** (Q2): `shared::hitbox::Segment { bottom, top, rx, rz }` (metres above the feet; `rx` the half-width along the body's right, `rz` along its facing). An elliptical cylinder around the duelist's vertical axis, turned by the duelist's yaw exactly like the drawn model (`mesh.rotation.y = yaw`; yaw 0 faces −z, so at yaw 0 `rx` is along world x and `rz` along world z). Round pieces just have `rx ≈ rz`. |
| D3 | **Measuring** (Q3): `client/scripts/measure-hitboxes.mjs` measures the white and the black node of each kind, as the duel draws them, and the table takes the **larger radius of the two colours per band** (one hitbox fits both sides' models; the black set sits ≈ 0.02 m off its squares along z, found in implementation, R-impl): horizontal centre = the model-board square centre of the node's **world** translation (as `pieceTemplate` in `client/src/render/scene.ts`, `MODEL_SQUARE_SIZE` 0.0578880906, which uses the local position; `measureBands` asserts the two agree, i.e. no transformed parent) (R2), feet = the node's lowest point, scale = 1.8 / node height (as `scaleToHeight`). For each 0.1 m band (18 bands, feet first) every triangle is **clipped to the band's height range** (not vertex-sampled: that is the 0.00-gap bug) and the band's `rx` = max `|x − cx|`, `rz` = max `|z − cz|` over the clipped polygons (model x ↔ body right, model z ↔ body facing axis: the drawn body is the template turned only by `rotation.y = yaw`, no per-colour offset; the knight's head lies along model ±z (measured: z ±0.5, x ±0.27), so M2 failing means an axis swap; the ellipse is symmetric so the facing's sign does not matter) (R3). No padding (Q5). Radii rounded **up** to 0.01 m as `Math.ceil(v * 100 - 1e-6) / 100`; `bottom`/`top` are `Number((k / 10).toFixed(2))` (R7). |
| D4 | **Merging** (Q3): bands are walked feet first; a band joins the current run when, with it added, the run's spread stays ≤ 0.02 m on each axis (max − min of the run's `rx`, and of its `rz`; so slow drift cannot chain, R6); the run's radii are the max of its bands (never smaller than any band it covers). Otherwise it starts a new run. Each run is one segment `{bottom, top, rx, rz}` with `bottom`/`top` multiples of 0.1 (rounded to 2 decimals). |
| D5 | **Files** (Q3): the script writes the table to **`shared/hitboxes.json`** and a byte-identical copy to **`client/src/game/hitboxes.json`** (the client's Docker build only sees `client/`). Format: `{ "pawn": [ {"bottom":0,"top":0.4,"rx":0.48,"rz":0.48}, … ], "knight": …, "bishop": …, "rook": …, "queen": …, "king": … }` (lowercase kind names, `serde` `PieceKind` naming), pretty-printed, 2-space indent, trailing newline. Usage: `node scripts/measure-hitboxes.mjs [glb]` prints the per-band table and writes both files; `--check` writes nothing and exits non-zero when either file differs from what it would write. The hand-written `const` tables in `shared/src/hitbox.rs` go away. |
| D6 | **Rust loading**: `shared::hitbox::hitbox(kind) -> &'static [Segment]` parses `include_str!("../hitboxes.json")` once (`std::sync::LazyLock`), panicking with a clear message on a malformed file (guarded by tests). `Segment` derives `Deserialize`. |
| D7 | **Hit maths** (Q2): `hit_distance(from, d, target_feet, target_yaw, segments)` (server `combat.rs`). The eye-relative-to-feet offset `o` and direction `d` are turned into the target's body frame by the inverse of the model's yaw rotation: for a world vector `(x, y, z)`, body `x' = x·cos(yaw) − z·sin(yaw)`, `z' = x·sin(yaw) + z·cos(yaw)`, `y' = y`. Each segment is then tested as an infinite cylinder in scaled space (`x'/rx`, `z'/rz`, unit radius) intersected with its caps; the ray parameter is unchanged by the scaling, so the returned distance stays in world metres along the unit `d`. `sin_cos(yaw)` once per call. The vertical-ray epsilon (`a < 1e-9`) is tested on the scaled horizontal part, `(dx'/rx)² + (dz'/rz)²` (R5). A ray starting inside enters at 0 (as today). Non-finite input → `None` (as today, `target_yaw` included). |
| D8 | **Rewind with yaw** (Q2): the per-duelist history stores `(tick, feet, yaw)`; `rewound` returns both. `Combat::tick`'s `pos: [[f32; 3]; 2]` parameter becomes `bodies: [Placed; 2]` with `pub struct Placed { pub feet: [f32; 3], pub yaw: f32 }` (feet and yaw at the end of the tick; `Duel::tick` fills it from `Transform.motion.pos` and `Transform.yaw`). A pull is checked against the target's rewound feet **and** rewound yaw; the shooter is never rewound (lag-compensation D1). |
| D9 | **Debug view** (Q6): `?hitboxes` in the page URL (any value, `new URLSearchParams(location.search).has("hitboxes")`) adds, to each opponent duel body, wireframe ellipse rings at every segment's bottom and top plus 4 vertical lines (±rx, ±rz) per segment, from `client/src/game/hitboxes.json` (`resolveJsonModule`), picked by the body's piece kind (the kind `meshFor` already builds the body from). The rings are children of the **outer** body group (positioned + yawed like the server hitbox), **not** the pose group, so they do not lean/hop. Pure helper `hitboxOutline(segments): Float32Array` (line-segment vertex pairs) in `client/src/render/hitboxOutline.ts`, wired in `Scene` where duel bodies are built. Off by default; no Settings entry. |
| D10 | **Hit rates** (Q5): no padding; the existing server tests are rerun; spreads are retuned only if a weapon test fails because of the new shapes (and `docs/game-design.md` notes it). Tests that assert old hand-tuned numbers are updated to the measured shapes, keeping what they check (thin stems, wide bases, knight head). Done in implementation: no spread retune was needed; the test "chest" aim moved from 1.0 m (now the pawn's measured thin neck, 0.18 m) to 1.1 m (its collar), and tests that mean "a wide knight" turn it side-on (yaw π/2; front-on it is 0.28 m wide). |
| D11 | **Docs**: this plan; GLOSSARY **Hitbox** updated (done); `docs/game-design.md` Movement section (generated elliptical hitbox turning with the duelist); CLAUDE.md + AGENTS.md (identical): a Rules entry `shared/hitboxes.json` ↔ `client/src/game/hitboxes.json` (generated, byte-identical, guarded by M4) (R1), and the hitbox command becomes "`cd client && node scripts/measure-hitboxes.mjs` (rewrites `shared/hitboxes.json` + the client copy)" instead of "then retune `shared/src/hitbox.rs`". No ADR: generating shared data from client assets is the existing arena pattern, and the shape is easy to change. |

## Expected behaviours (tests)

Measuring (`client/scripts/hitboxes.test.ts`, Vitest; the script module `client/scripts/hitboxes.mjs` exports pure `measureBands(doc, color)`, `mergeBands(bands)`, `hitboxTable(white, black)`, `hitboxJson(table)`):

- M1 (D3): every kind has 18 bands, every `rx`, `rz` > 0 (no 0.00 gaps), all ≤ 0.65 (the knight's head measures 0.61 with triangle clipping).
- M2 (D3): the knight's widest band between 0.8 m and 1.4 m has `rz` ≥ 1.5 × `rx`; for pawn, bishop, rook and queen every band has `|rx − rz|` ≤ 0.02.
- M3b (D4, R6): drifting bands `0.50, 0.51, 0.52, 0.53, 0.54` (rx = rz) give 2 segments: `0–0.3 (0.52)`, `0.3–0.5 (0.54)`.
- M7 (D3, code review): a synthetic triangle 1.8 m tall with corners only at the feet and the top is measured in every band (half-width 0.5 (1 − y/1.8) at each band's bottom).
- M6 (D3, R2): the pawn's measured centre is on the axis: in every band `|max x + min x| / 2` and `|max z + min z| / 2` ≤ 0.02 m (`measureBands` reports signed extents too).
- M3 (D4): `mergeBands` on synthetic bands `[0.50/0.50, 0.51/0.49, 0.30/0.30, 0.31/0.31, 0.10/0.40]` gives 3 segments: `0–0.2 (0.51, 0.50)`, `0.2–0.4 (0.31, 0.31)`, `0.4–0.5 (0.10, 0.40)`; every segment's radii ≥ each covered band's; segments are contiguous from 0 to the last band's top.
- M4 (D5): the shipped `shared/hitboxes.json` equals `hitboxJson(mergeBands(measureBands(chess-set.glb)))` byte for byte, and `client/src/game/hitboxes.json` is byte-identical to it (the generated file is current).
- M5 (D3): black and white measure within 0.03 m of each other in every band. M5b: `hitboxTable(white, black)` takes the larger radius per band, keys in `PieceKind` order.

Shared (`shared/src/hitbox.rs` tests):

- S1 (D6): every kind's segments stack from 0 to `BODY_HEIGHT`, contiguous, `bottom < top`, `0 < rx, rz ≤ 0.65`.
- S2: thin stems: bishop, queen and king narrow under 0.2 m (`max(rx, rz)`) somewhere between 0.5 and 1.2 m (implementation: the measured stems sit at 0.6–1.1 m, not at the old hand-tuned 0.7 m); wide bases: pawn, rook and knight > 0.4 at 0.2 m; the knight at 1.0 m has `rz` > `rx` + 0.1.

Server (`server/src/game/duel/combat.rs` tests; target knight, feet at origin, shot at 1.0 m height, pitch 0):

- H1 (D7): target yaw 0. A shot travelling along +x (side-on, across the knight) on the line z = −0.4 (0.4 m in front of its axis) **hits** (inside `rz`); a shot along −z passing 0.4 m to the side (x = 0.4) **misses** (outside `rx`).
- H2 (D7): the same two shots against yaw π/2 swap: the first misses, the second hits.
- H3 (D7): a round segment (`rx = rz = 0.4`) gives the same hit/miss and the same distance (±1e-5) at yaw 0, 1.0 and 2.5 (round shapes ignore yaw); the existing `hit_distance_measures_to_the_front_of_the_body` holds with `UNIFORM_HITBOX` (now `rx = rz = 0.4`).
- H2b (D7, code review): at yaw π/4 (a diagonal turn, where the two turn directions differ) a long thin synthetic segment is hit 0.8 m ahead along its facing, placed by three.js `rotation.y` maths, and missed at the mirror point.
- H3b: a round segment misses 0.5 m off its axis at yaw 0, 1.0 and 2.5.
- H4 (D7): non-finite `target_yaw` → no hit.
- H4b (D7, R5): a vertical shot (pitch −π/2) from above the knight at yaw 0: at horizontal offset (0, 0, −0.4) hits (inside the ellipse), at (0.4, 0, 0) misses.
- H5 (D8): rewind with yaw: the knight target holds its feet still; ticks 1–9 at yaw 0, tick 10 at yaw π/2. At tick 10 a shot along −z passing x = 0.4 with `view_tick = 7` **misses** (checked against yaw 0, thin side); the same shot with `view_tick = 10` **hits**; with `view_tick = 15` (future) it hits (present yaw). H5b: the duel's history starts at match tick 100 (target yaw 0) and the target turns to π/2 at tick 101; at tick 101 the same shot with `view_tick = 95` (older than the history, within the cap) uses the oldest entry's feet **and** yaw (tick 100, yaw 0) → misses (R4).
- H6 (D8, D10): existing duel, lag-compensation, weapon and movement tests pass with `Placed` fixtures (feet as before, yaw as the duelist's); assertions that encoded the old hand-tuned radii are updated to the generated shapes, keeping their intent.

Client (`client/src/render/hitboxOutline.test.ts`):

- V1 (D9): `hitboxOutline([{bottom:0, top:1, rx:0.5, rz:0.25}])` returns pairs of points; every ring vertex at y = 0 or y = 1 lies on the ellipse `(x/0.5)² + (z/0.25)² = 1` (±1e-6); there are 4 vertical lines from y 0 to 1 at (±0.5, 0) and (0, ±0.25).
- V2 (D9): an empty list returns an empty array; 2 segments give twice the vertex count of 1.

## Edge cases and errors

- Bands where only a thin part of a triangle falls (clipped polygon of zero area) still count their clipped extent.
- A band with no geometry at all (impossible on the shipped set) would give 0 → M1 fails, by design.
- Asymmetric bands (the knight's chest, −0.53…+0.23 m along z) take the larger side as `rz`: slight over-cover on the short side, accepted (no centre offsets, out of scope).
- Yaw wraps freely (any real value); only `sin`/`cos` are used.
- The rewound yaw is the end-of-tick yaw; the shooter saw an interpolated one, the same approximation the rewind already makes for feet (R4).
- A view tick older than the history: the oldest `(feet, yaw)` (as today for feet).
- Malformed `shared/hitboxes.json`: S1 fails in tests; at runtime the first `hitbox()` call panics with "shared/hitboxes.json: <serde error>".

## Affected files and interfaces

- `client/scripts/measure-hitboxes.mjs`: triangle clipping, x/z split, square-centre origin, merge, writes both JSON files, `--check`; exports `measureBands`, `mergeBands`, `hitboxJson` (the CLI runs only when executed directly).
- New `client/scripts/hitboxes.test.ts` (M1–M5).
- New `shared/hitboxes.json`, `client/src/game/hitboxes.json` (generated).
- `shared/src/hitbox.rs`: `Segment { bottom, top, rx, rz }` (`Deserialize`), `hitbox()` from JSON (S1–S2).
- `server/src/game/duel/combat.rs`: `Placed`, history with yaw, `rewound` → `Placed`, `hit_distance(.., target_yaw, ..)`, elliptical `cylinder_entry`, `UNIFORM_HITBOX` with `rx`/`rz` (H1–H6).
- `server/src/game/duel/mod.rs`: `Duel::tick` builds `[Placed; 2]`.
- New `client/src/render/hitboxOutline.ts` (+ test); `client/src/render/scene.ts`: draw the outline under `?hitboxes`.
- Docs (D11).

## Implementation order (vertical slices)

1. **Measure + generate**: script (clip, split, merge, write, `--check`), `hitboxes.test.ts` M1–M5, generated JSON files.
2. **Shared table from JSON + elliptical, yaw-turned hit maths** (one slice so shape-dependent tests change once, R8): `Segment { rx, rz }`, `hitbox()` loads JSON (S1–S2); `hit_distance` with `target_yaw` (H1–H4b), passing the target's present yaw; existing tests updated (H6 part).
3. **Rewind with yaw**: `Placed`, history `(tick, feet, yaw)` (H5, H5b, H6).
4. **Debug view**: `hitboxOutline` (V1–V2) + `?hitboxes` wiring in `Scene`.
5. **Docs** (D11); full suite, lint, typecheck.
