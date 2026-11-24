# Plan: rendering and loading performance

Issue: #57. Relies on: [docs/performance-review.md](../performance-review.md) (verified findings #1, #2, #3, #5, #7),
[GLOSSARY.md](../../GLOSSARY.md) (**Arena**, **Arena pool**, **Arena model**, **Board theme**), plans
[arena-model](arena-model.md) D9 (blockout until the model loads), [arena-pool](arena-pool.md), [crypt-arena](crypt-arena.md)
D4 (composed kit arenas), [board-themes](board-themes.md) (`kitColor`). No ADR (client-side, reversible).
Qn = the grilling questions (all answered "yes"); Rn = plan-review findings.

## Goal

Duels draw each arena in a handful of draw calls instead of 552–650, high-DPI screens stop rendering 4–9× the pixels,
returning players keep three.js cached across deploys, the pool arenas are already downloaded (and merged) when a duel
opens, and retired arena models stop shipping. Nothing looks different, except that on screens with a pixel ratio of 2 or more antialiasing (MSAA) is off, where it adds little (D3, R7).

## Out of scope

Server allocations, per-frame text writes and per-frame garbage (review #4, #6, #8: negligible); replacing
`OutlineEffect`; instancing; changing arena layouts, collision boxes or the arena pool itself.

## Decisions

| # | Decision |
| --- | --- |
| D1 | **Merge on the client** (Q1): after an arena model loads, its meshes are merged into **one mesh per material** (`client/src/render/arenaMerge.ts`, pure, `mergeByMaterial(root: Object3D): Object3D`): each mesh's geometry is converted to non-quantized `Float32` `position` and `normal` (meshopt quantization is undone via `getX/getY/getZ`, which apply normalization), transformed by the mesh's world matrix (normals by its normal matrix, renormalized), and appended (indexed, `Uint32` indices) to its material's group. Other attributes are dropped (the kit and placeholder models carry none the toon materials use). A source whose world matrix has a negative determinant (mirrored) gets its triangles' winding flipped (two indices swapped per triangle) so it still faces outwards, as three does at draw time (R1 of round 2). Index offsets accumulate per group (each source's indices shifted by the vertices already in its group; a non-indexed source gets sequential indices), and each merged geometry gets `computeBoundingBox` and `computeBoundingSphere` (frustum culling; a merged mesh spans the room, so it is effectively never culled). The result is a `Group` of `Mesh`es, one per distinct **source** material, in first-seen order, each keeping that source material, `Mesh.name` = the material's name; no `userData` is copied (outline flags live on the output materials). The draw count per render pass (the outline pass doubles it) is therefore the number of distinct source materials (13 per kit arena today): an upper bound, since two source materials of one colour map to one toon material but stay two meshes (R4). Instancing is rejected: `OutlineEffect` (three 0.170) has no instancing support. The merge runs on the main thread once per arena (tens of ms, about 200k vertices); during the prefetch on the board view that is a one-time hitch per arena, accepted (R6). |
| D2 | **Merged once, cached** (Q2): a new `client/src/assets/arenas.ts` exports `loadArena(name): Promise<Object3D>` = `loadModel(arenaModelPath(name))` then `mergeByMaterial(gltf.scene)`, cached by name (a rejected load is evicted, D6). `loadArenaModel` (arenaModel.ts) takes that loader (`load(name) → Promise<Object3D>`) instead of the raw glTF one; it keeps the `arenaModelPath` unsafe-name guard (an unsafe name never reaches `load`), never rejects (a load or merge failure warns and returns null, keeping the blockout), and keeps `isCurrent` (R3). `buildArenaModel` only clones and assigns the theme's toon materials, as today, so a theme change (which rebuilds the arena) stays a clone-and-remap of the cached merged root. The cached merged root and its geometry are never disposed (clones share it; `disposeBlockout` only frees blockouts, as today). |
| D3 | **Pixel ratio** (Q3): pure `renderQuality(dpr: number): { pixelRatio: number; antialias: boolean }` (`client/src/render/quality.ts`): `pixelRatio = min(dpr, 2)`, `antialias = dpr < 2`. `GameScene` constructs its `WebGLRenderer` with `antialias` from it and calls `setPixelRatio(pixelRatio)` (replacing `setPixelRatio(devicePixelRatio)`), both read from `devicePixelRatio` at construction. |
| D4 | **Bundle** (Q4): `client/vite.config.ts` gains `build.rollupOptions.output.manualChunks`: any module id under `node_modules/three/` goes to the chunk `vendor-three`. |
| D5 | **One pool list** (Q5): `client/assets-src/arenas/pool.json` = `["crucible", "crossroads", "monolith", "split"]` (the order of `shared::arena::pool()`). `scripts/optimize-models.mjs` still composes **every** layout (their collision boxes in `shared/arenas/` stay, server tests use them) but ships a model in `public/models/arenas/` only for names in the list (plus `placeholder.glb`, as today); `public/models/arenas/crypt.glb` and `courtyard.glb` are deleted. The client imports the list for prefetching (D6). A Rust test in `shared/src/arena.rs` asserts `pool()` names equal the list (`include_str!("../../client/assets-src/arenas/pool.json")`, test-only). The list lives in `client/` (not `shared/`) because the client's Docker build sees only `client/`; consequence: `shared`'s tests need the whole repo (CI has it; the server Docker stage builds without tests, unaffected) (R8). |
| D6 | **Prefetch and retry** (Q6): `prefetchArenas(names, load)` (in `assets/arenas.ts`) loads the names **one after another**, each awaited before the next, ignoring failures (each failure warned once), returning when done. `main.ts` calls `void prefetchArenas(POOL, loadArena)` on the `matchStarted` effect. `loadModel` (`assets/loader.ts`) and `loadArena` evict a rejected promise from their caches, so a later call retries (fixes the review's "cached rejection" pitfall for every model). For testability, both caches come from one pure helper `cached(load)` (`assets/cache.ts`: `(key) => Promise<T>`, caching successes, evicting failures). |
| D7 | **Docs**: this plan; `docs/performance-review.md` gets a "Done in #57" note; CLAUDE.md + AGENTS.md (identical): the arena command line notes that only `pool.json`'s arenas ship, and the client unit-test list gains `render/arenaMerge`, `render/quality` and `assets/cache` (R12). |

## Expected behaviours (tests)

`client/src/render/arenaMerge.test.ts` (three without WebGL):

- A1 (D1): three meshes sharing two materials (A, A, B), each under a parent with a translation/rotation/scale: the
  merged group has 2 meshes, materials `[A, B]` in that order; vertex counts are the sums (A: two sources, B: one);
  every merged position equals the source vertex transformed by its world matrix (±1e-6); merged normals are unit
  length and equal the source normals transformed by the normal matrix.
- A2 (D1): a source with a normalized `Int16` position attribute (quantized, as meshopt) merges to the dequantized
  world positions (±1e-4).
- A3 (D1): the merged group's bounding box equals the source root's world bounding box (±1e-6).
- A5 (D1): a mirrored source (a parent with scale `(-1, 1, 1)`) keeps facing outwards: its merged triangle's normal from the winding (cross product of the edges) points the same way as its merged vertex normals.
- A4 (D1): extra attributes (`uv`) are dropped; a non-indexed source gets sequential indices; an empty root gives an
  empty group.

`client/src/assets/cache.test.ts`:

- K1 (D6): two calls for the same key load once; different keys load separately.
- K2 (D6): a rejected load is evicted: the first call rejects, a second call loads again and resolves.

`client/src/render/arenaModel.test.ts` (rewritten for the new loader, R3):

- L1 (D2): `loadArenaModel("placeholder", theme, load, () => true)` calls `load("placeholder")` and returns the toon-built clone of what it resolves to; an unsafe name (`"../x"`) returns null without calling `load`; a rejecting `load` (a failed download or merge) returns null and never rejects; `isCurrent() === false` when it resolves returns null.

`client/src/assets/arenas.test.ts` (prefetch with an injected loader):

- R1 (D6): `prefetchArenas(["a","b","c"], load)` calls `load` with `a`, then `b` only after `a` settled, then `c`; it
  resolves after `c`.
- R2 (D6): a failing `b` does not stop `c`; `prefetchArenas` still resolves.

`client/src/render/quality.test.ts`:

- Q1 (D3): `renderQuality(1)` = `{1, true}`; `1.5` → `{1.5, true}`; `2` → `{2, false}`; `3` → `{2, false}`.

`client/scripts/models.test.ts` / `arena-model.test.ts` (shipped models, pool):

- P1 (D5): `pool.json` lists exactly the shipped kit arenas: `public/models/arenas/*.glb` minus `placeholder.glb`
  equals `pool.json` (so `crypt.glb` / `courtyard.glb` are gone); each pool name has `shared/arenas/<name>.json`.
- P2 (D1, review #7): each shipped pool arena uses ≤ 40 distinct materials across its mesh primitives (so it merges
  to ≤ 40 draw calls per pass; today 13).
- P2b (D1): no shipped pool arena has a `COLOR_0` (vertex colour) attribute, which the merge would drop.
- P3 (R1): `kit-tint.test.ts` loads the shipped pool arenas from `pool.json` (not the hard-coded six) and still finds more than 10 kit colours.
- P4 (R2): `models.test.ts`'s must-exist list is `placeholder.glb` plus the `pool.json` arenas (no `crypt.glb` / `courtyard.glb`).
- The existing layout tests keep covering every layout's boxes (crypt and courtyard layouts and boxes remain), but the "shipped model fits its generated boxes" block in `arena-model.test.ts` (`describe.each(LAYOUTS)`, reading `public/models/arenas/<name>.glb`) runs over the shipped pool arenas only (`pool.json`).

Rust (`shared/src/arena.rs`):

- S1 (D5): `pool()` names equal `client/assets-src/arenas/pool.json`, in order.

Build (by inspection, D4): `npm run build` emits a `vendor-three-*.js` chunk and a smaller `index-*.js`.

By eye: a duel in each pool arena looks the same as before (toon colours, `kitColor` tint per Board theme, glowing
emissives, outlines, seams); no blockout flash on the first duel in an arena after the prefetch finished.

## Edge cases

- A model that fails to merge (unexpected attributes): `loadArena` rejects, is evicted, the duel keeps the blockout
  (existing D9 behaviour) and retries on the next duel.
- The placeholder arena (tests, old generator) merges too; its role-named materials (`floor`, `wall`, …) survive
  because each merged mesh keeps its source material (and name).
- Prefetch while a duel is already loading the same arena: both share the cached promise.
- A 404 for a pool arena is retried on each prefetch and duel start (one request each; accepted, R10). A rejoin or a second match re-runs the prefetch: cache hits. The `vendor-three` chunk is the JS bundle only; models still load from `VITE_ASSETS_URL` (R11).
- `devicePixelRatio` changing at runtime (moving the window to another screen) is not followed (as today).

## Affected files

- New: `client/src/render/arenaMerge.ts` (+ test), `client/src/render/quality.ts` (+ test), `client/src/assets/cache.ts`
  (+ test), `client/src/assets/arenas.ts` (+ test), `client/assets-src/arenas/pool.json`.
- Changed: `client/src/assets/loader.ts` (uses `cached`), `client/src/render/arenaModel.ts` + `arenaModel.test.ts` (takes the merged loader), `client/scripts/kit-tint.test.ts` (pool list),
  `client/src/render/scene.ts` (renderer quality, `setArena` uses `loadArena`), `client/src/main.ts` (prefetch on
  `matchStarted`), `client/vite.config.ts`, `client/scripts/optimize-models.mjs`, `client/scripts/models.test.ts`,
  `client/scripts/arena-model.test.ts`, `shared/src/arena.rs` (test), docs (D7).
- Deleted: `client/public/models/arenas/crypt.glb`, `courtyard.glb`.

## Implementation order

1. `renderQuality` + renderer wiring (Q1).
2. `vendor-three` chunk (D4; check the build output).
3. `cached` + loader eviction (K1, K2).
4. `mergeByMaterial` (A1–A4) and `loadArena` wired into `loadArenaModel` / `setArena` (D2, L1). Deletes nothing, so `kit-tint` and `models.test` stay green (R13).
5. `pool.json`, shipped-model filter, retired models deleted, Rust pool test, and in the same commit `kit-tint.test.ts`, `models.test.ts`, `arena-model.test.ts` moved to the pool list (P1–P4, S1); `npm run build` typechecks the JSON import (R9).
6. `prefetchArenas` + `main.ts` (R1, R2); check by eye.
7. Docs (D7).
