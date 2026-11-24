# Performance review (2026-11-24)

> **Done in #57** (plan [render-performance](plans/render-performance.md)): #7 (arenas merged by material on the
> client: 552–650 draw calls per pass → 13), #1 (pixel ratio capped at 2, no MSAA at DPR ≥ 2), #3 (`vendor-three`
> chunk; its hash changes only when three.js or the set of three exports the app uses changes), #2 (pool arenas
> prefetched when a match starts; failed loads retried), #5 (only `pool.json`'s arenas ship). #4, #6, #8 left as is.

Read-only review of the hot paths: the server's 60 Hz tick and snapshot fan-out, and the client's frame loop, render,
HUD, loading and bundle. Findings are from reading the code, not from profiling a live match. Ranked by likely impact.

## Findings

| # | Where | Problem | Proposed fix | Expected gain |
|---|---|---|---|---|
| 1 | `client/src/render/scene.ts:149` | `this.renderer.setPixelRatio(devicePixelRatio)` is uncapped: on a 2× or 3× display the canvas renders 4–9× the pixels, and `OutlineEffect` (scene.ts:93, used in `render`, ~572) draws the scene twice each frame, with `antialias: true` (scene.ts:91). | `setPixelRatio(Math.min(devicePixelRatio, 2))`, maybe 1.5 in duels. | Large on high-DPI laptops and phones: the biggest GPU cost (frame rate, heat). |
| 2 | Arena models: `scene.setArena` → `loadArenaModel` (`client/src/render/scene.ts`, `client/src/render/arenaModel.ts`) | Each arena's model (~375–397 KB: `client/public/models/arenas/{crucible,crossroads,monolith,split}.glb`) is only fetched when a duel opens in it; until it loads, the box blockout shows. | Prefetch the 4 pool arenas in the background once a match starts. | Medium: no blockout on first duels. |
| 3 | `vite` build (`client/vite.config.ts`) | One 748 KB JS chunk (202 KB gzip), mostly three.js; its hashed name changes every deploy, so returning players re-download all of it. | Split three.js into its own chunk (`build.rollupOptions.output.manualChunks`), cached across deploys. | Medium: load time for returning players. |
| 4 | `client/src/ui/hud.ts:163` `setStatus`; `client/src/ui/menu.ts:441` `tick` (matchmaking timer) | Both set `textContent` every frame, even when the text is unchanged (called from `main.ts`'s frame loop: `hud.setStatus(view.status ?? "")`, `menu.tick(Date.now())`), replacing a text node 60×/s and invalidating layout. | Write only when the text changed (as the other HUD setters already do). | Small; cheap. |
| 5 | `client/public/models/arenas/crypt.glb`, `courtyard.glb` | Retired arenas (~1.1 MB) still ship in `public/` (and so in `dist/` and the Docker image); never loaded at runtime. | Stop shipping them (tests reference them: `client/scripts/models.test.ts`); keep the sources. | Small: image/deploy size only. |
| 6 | Server per tick: `Duel::tick` / `Duel::entities` / `Duel::visible_to` (`server/src/game/duel/mod.rs`), `Match::on_tick` (`server/src/game/mod.rs`), `spread` (`server/src/game/duel/combat.rs`) | A few small allocations per tick per match: player names cloned into every `EntityState`, the entity list cloned per side by `visible_to`, `shots.clone()` per side, a `Vec<Fired>` per seat, a `Vec` of directions per pull. | `Arc<str>` names, fewer clones. | Negligible at 2 players per match; skip unless entity counts grow. |

## Checked and fine

- Collision: ~84–110 arena boxes (`shared/arenas/*.json`); movement and shots test every box linearly. At worst a few
  hundred thousand AABB tests per second per match: sub-millisecond.
- Client prediction replays only unacknowledged inputs (`client/src/game/prediction.ts` `reconcile`), bounded by the
  round trip; the interpolation buffer is capped (`MAX_BUFFER`, `client/src/game/interpolation.ts`).
- Network: binary snapshot and input frames (ADR-0010), TCP_NODELAY (plan tcp-nodelay), one encode per client per tick.
- Effects reuse fixed pools and scratch vectors (`client/src/render/effects.ts`); most HUD setters write on change only.
- The scene is not rendered while a full menu page covers the game (`menu.coversGame()` in `main.ts`).

## Verification (independent agent, 2026-11-24)

Each finding was checked against the code (and `npm run build`). Verdicts:

| # | Verdict | Evidence and notes on the fix |
|---|---|---|
| 1 | **Confirmed** | `scene.ts:149` uncapped, never reset on resize (~189); `antialias` :91, `OutlineEffect` :93, `outline.render` :572. In three 0.170 `OutlineEffect.render` renders once, then `renderOutline` renders again (`OutlineEffect.js:416-450`), and traverses the whole scene twice per frame to swap materials. Fix sound; also consider dropping `antialias` when DPR ≥ 2. |
| 2 | **Confirmed** | `setArena` (`scene.ts:271-279`) builds the blockout, then `loadArenaModel`; nothing prefetches. Pitfalls: `assets/loader.ts` caches by path **including a rejected promise forever** (a failed prefetch would leave that arena on the blockout for good); the client does not know the pool's names (hard-code them or send them, a new client/server mirror); `buildArenaModel` (clone + toon materials) still runs at duel start. |
| 3 | **Confirmed** | One `index-*.js` of 748.49 kB (202.20 kB gzip); `vite.config.ts` has no `build` section. Fix sound; the three.js chunk stays cached only while the three version is unchanged. |
| 4 | **Partly true (overstated)** | The writes are unconditional (`hud.ts:162-164`, `menu.ts:438-442`, called at `main.ts:593`, `:599`), but `setStatus` is non-empty only while rejoining (`clientMatch.ts:284-296`; writing `""` into an empty element changes nothing), and `menu.tick` only runs its write while queued, when the matchmaking page covers the game and the scene is not drawn (`main.ts:591`). Negligible. Also: `setStats` (`hud.ts:359`) rebuilds its text every frame while the F3 stats are shown. |
| 5 | **Confirmed, fix has a pitfall** | `crypt.glb` 560 KB + `courtyard.glb` 544 KB reach `dist/`; never loaded at runtime (server uses `arena::crypt()` only under `cfg!(test)`, `server/src/game/mod.rs:370`). But `scripts/optimize-models.mjs:20-27` composes every `*.layout.json` into `public/models/arenas/`, so `npm run optimize:models` would bring them back: the fix needs a list of shipped layouts (or the retired layouts moved out). `models.test.ts:16` and `arena-model.test.ts:138, 238-251` reference them; `shared/arenas/{crypt,courtyard}.json` must stay (server tests). |
| 6 | **Confirmed, negligible** | Name clones (`duel/mod.rs:476`), `visible_to` clones (:441-461), per-side `visible_to` + `shots.clone()` (`game/mod.rs:1004-1005`). Nit: `Vec<Fired>` and `failed` start as `Vec::new()`, which does not allocate unless pushed to. |
| Checked and fine | **All confirmed** | Box counts 84–110; reconcile replays only unacked inputs (`prediction.ts:69-71`); `MAX_BUFFER` cap (`interpolation.ts:29`, :82); `set_nodelay` (`gateway/mod.rs:29`); one encode per session (`session.rs:75`); pooled effects; `coversGame` skip (`main.ts:591`). |

### Missed by the review

| # | Where | Problem | Proposed fix | Expected gain |
|---|---|---|---|---|
| 7 | Kit arena models (`client/public/models/arenas/*.glb`, composed by `client/scripts/compose-arena.mjs`) | Each arena has 169–217 nodes reusing only 5–8 meshes and 13 materials, with no merging or instancing: **552–650 draw calls per arena** (counted from the shipped files: crucible 650, crossroads 632, monolith 552, split 650), and `OutlineEffect` draws everything twice, so ≈ 1,100–1,300 draw calls per duel frame, plus two full scene traversals per frame (including the hidden board, tiles and pieces). | Merge static geometry by material when the model is composed or built (`BufferGeometryUtils.mergeGeometries`), or `InstancedMesh` per kit piece: ≈ 13–35 draws per pass. | **Likely the largest CPU/GPU cost in duels**, more than #2, and possibly more than #1 on low-DPI screens. |
| 8 | Per-frame garbage: `setCard` key string (`hud.ts:284`), `new Set` in `scene.sync` (`scene.ts:436`), the stats object (`main.ts:598`) even when hidden, `match.view(now)`'s fresh objects | Small allocations every frame. | Reuse objects; build stats only when shown. | Minor. |

### Revised priority

1. **#7** arena draw calls (merge or instance at compose/build time).
2. **#1** cap the pixel ratio (a one-line change).
3. **#3** split three.js into its own chunk.
4. **#2** prefetch the pool arenas (mind the cached-rejection pitfall).
5. **#5** stop shipping retired arenas (needs a shipped-layout list in `optimize-models.mjs`).
6. **#4, #6, #8**: negligible; only if touching those files anyway.
