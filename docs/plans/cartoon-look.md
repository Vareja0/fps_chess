# Plan: cartoon look with cel shading and outlines

> **Superseded in part by #32 (dark look):** the palette (D3), lighting (D6), background/fog and the gradient steps (D2: now 40, 130, 255) changed; `client/src/render/palette.ts` is the source of truth. Toon materials, outlines and the highlight visibility rule stay.

Issue: #16. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Board**, **Board view**, **First-person view**, **Duel**, **Side**),
[ADR-0002](../adr/0002-threejs-client-with-hand-mirrored-protocol.md) (Three.js client),
[docs/architecture/README.md](../architecture/README.md) (rendering row). No new glossary terms or ADRs: every choice
here is a rendering detail and easy to reverse.

## Goal

Replace the chess set's photo-like PBR look with a cartoon look that reads clearly in the board view and in
first-person duels: toon shading in flat light bands, dark outlines, flat colours, a brighter palette.

## Out of scope

- Inverted-hull outlines or screen-space edge detection (fallbacks; a follow-up issue if `OutlineEffect` is not good enough, D7).
- Custom toon shaders, shadows, post-processing.
- Arena art (#9), duel view polish (#10).
- Any server or protocol change.

## Decisions

| # | Decision |
| --- | --- |
| D1 | **Textures dropped** (Q1a): every texture is stripped from the shipped `chess-set.glb`. The model's pieces keep their geometry with flat colours. The model's board keeps only its slab/frame geometry, every mesh of its node coloured flat (`frame`), placed as today (scaled by `PIECE_SCALE`, playing surface at y = 0). The squares are 64 toon tiles that are always present: boxes `SQUARE_SIZE × 0.2 × SQUARE_SIZE` as today, shifted up so their tops are at **y = 0.01** (centres at y = -0.09), on the `SQUARE_SIZE` grid; they cover the model's (formerly textured) playing area, which today's code already assumes matches the grid (`MODEL_SQUARE_SIZE`). Picking still intersects the y = 0 plane (0.01 off is negligible). Highlights move to y = 0.03 (tiles) and 0.04 (discs), above the tile tops. Before the model loads only the tiles show. |
| D2 | Toon shading: every board, frame, piece (model and placeholder) and duel player mesh uses `THREE.MeshToonMaterial` with one shared gradient map of **3** steps (Q2): a 3×1 `DataTexture` (`RedFormat`, values 80, 160, 255 of 255), `NearestFilter` for min and mag, no mipmaps. One cached material per colour. |
| D3 | Palette (Q3), in `client/src/render/palette.ts`: white pieces `#F4EFE6`, black pieces `#3A3F4B`, light squares `#F3E3B5`, dark squares `#7FA65A`, frame `#5B3A29`, background and fog `#8FD3F0`, highlights check `#FF3B3B`, selected `#1E90FF`, last move `#FFD000`, targets `#00C46A`, outline `#1A1A1A`. Square a1 (file 0, rank 0) is dark, as today. |
| D4 | Duel player capsule (Q4): toon, coloured by the duelist's side with the piece colours. The two duelists are always of opposite sides and the client never draws its own body (`sync(..., skip = myId)`), so every drawn body is the opponent's. The opponent's side is derived inside `GameScene.startBoardView(mySide)` (already called on every `match_started`: new match, Play again and rejoin): it stores `opposite(mySide)` and removes existing player meshes from the scene and the cache, so the next `sync` builds them in the new colour. Before any match, white. No new public method, no `main.ts` change, no protocol change. |
| D5 | Highlights (Q5, Q8): tile tints stay `MeshBasicMaterial` (unlit, transparent, opacity **0.55**, was 0.45) and target discs (opacity 0.85); both opt out of outlines (`material.userData.outlineParameters = { visible: false }`, which `OutlineEffect` reads from the material). Visibility metric (Q8): each highlight colour blended at its opacity over each square colour differs from that square by **CIE76 ΔE ≥ 30** (sRGB → linear → XYZ D65 → Lab). With D3's palette the minimum is 33.2 (target on dark). Luminance contrast is not used: highlights differ by hue. |
| D6 | Lighting (issue): `HemisphereLight(0xffffff, 0x8fa0b0, 1.0)` + one `DirectionalLight(0xffffff, 1.6)` at `(10, 30, 10)`; no shadows. Fog `Fog(background, 60, 160)`. |
| D7 | Outlines (Q7): `new OutlineEffect(renderer, { defaultThickness: 0.004, defaultColor: outline as [r, g, b] 0..1, defaultAlpha: 1 })`, created in the `GameScene` constructor. `GameScene.render` calls `effect.render(scene, camera)` instead of `renderer.render`. `renderer` stays public (`main.ts` uses its `domElement`); resize keeps calling `renderer.setSize` (the effect's `setSize` only forwards to it). Fog applies to outlines (the effect copies `material.fog`). The effect draws the scene a second time for outlines; cost checked in C3. Applies in board view and first person. |
| D8 | Model pipeline: `client/scripts/strip-textures.mjs` reads `assets-src/chess-set.glb` with `NodeIO` (`@gltf-transform/core`, with `ALL_EXTENSIONS` from `@gltf-transform/extensions` registered), calls `dispose()` on every texture (which also clears the material slots), keeps `baseColorFactor` as is (the client replaces materials anyway), and writes `assets-src/.chess-set-untextured.glb` (git-ignored). `npm run optimize:models` = that script, then the existing `gltf-transform optimize` from the temp file into `public/models/chess-set.glb` without `--texture-compress` / `--texture-size`. The source file is uncompressed (no extensions), so no meshopt/webp decoder is needed to read it. `@gltf-transform/core` and `@gltf-transform/extensions` become explicit devDependencies (same version as the CLI); `client/.gitignore` (new) ignores the temp file. The regenerated model is committed. |
| D11 | Tiles opt out of outlines (`userData.outlineParameters.visible = false` on the two tile materials) so the board is not covered in a dark grid; the board's outline comes from the model frame (or nothing before it loads). |
| D10 | `toonify` replaces every mesh material, textured or not: the glb has no textures after D8, but the model may load before the regenerated file is deployed, and placeholders already use plain materials. It runs once per template (at load) and on placeholders, never per clone. |
| D9 | Screenshots and FPS (Q6): I try headless Firefox for before/after screenshots; the board only appears after two tabs pair, so the real before/after captures and the FPS check (dev tools, 32 pieces) are a manual step for the user. Whatever screenshots exist go to `docs/screenshots/cartoon-look/` and are linked here. |

## Expected behaviours (test cases, Vitest, node environment)

Palette (`client/src/render/palette.ts`, pure; colours as `0xRRGGBB` numbers):

- T2. `blend(over, under, opacity)`: `#FF0000` over `#0000FF` at 0.5 → `#800080` (rounded per channel); opacity 1 → `over`; 0 → `under`.
- T3. `deltaE(a, b)`: identical colours → 0; `#FFFFFF` vs `#000000` → 100 (± 0.5).
- T3b. Every highlight (check, selected, last move at the tile opacity; target at the disc opacity), blended over the light and over the dark square, has `deltaE(blended, square) ≥ 30`.

Toon materials (`client/src/render/toon.ts`, Three.js objects, no WebGL):

- T4. `gradientMap()` is a 3×1 texture whose `image.data` (a `Uint8Array`) is strictly increasing, `minFilter` and `magFilter` `NearestFilter`, `generateMipmaps` false; the same instance on every call.
- T5. `toonMaterial(color)` is a `MeshToonMaterial` with that colour and the gradient map; the same instance for the same colour.
- T6. `toonify(root, color)`: a group holding a textured and an untextured `MeshStandardMaterial` mesh (one nested deeper) → both now hold the very same `toonMaterial(color)` instance, neither holds its old material; returns `root`. (Cached singletons are shared across tests; tests only compare identities and colours.)

Scene meshes (`client/src/render/meshes.ts`, Three.js objects):

- T7. `buildBoard()`: 64 meshes; the mesh whose position x/z equals `squareCenter(a1)` has the dark-square toon material, those at b1 and a2 the light one; every tile's world bounding-box top is 0.01; both tile materials have `userData.outlineParameters.visible === false` (D11).
- T8. `placeholderPiece(kind, color)`: toon material in that side's piece colour.
- T9. `playerMesh(side)`: toon material in that side's piece colour. `GameScene` itself needs WebGL, so the opponent-side wiring (D4) is checked manually (C2).
- T10. `highlightMaterial(color)` and exported `TARGET_DISC_MATERIAL`: `MeshBasicMaterial`, transparent, opacities 0.55 / 0.85, `userData.outlineParameters.visible === false`.

Model (`client/public/models/chess-set.glb`, read as GLB JSON chunk):

- T11. The shipped model has no `images`, no `textures`, and no material references a texture.

Manual (user, D9):

- C1. Board view: board, frame and all 32 pieces show flat light bands and dark outlines; highlights (selected, targets, last move, check) clearly visible; no flicker between tiles and frame at max orbit zoom.
- C2. First person: the opponent's capsule is toon, outlined, in its side's colour.
- C3. Dev tools performance: no noticeable FPS drop with 32 pieces versus `main` before this change.
- C4. Network tab: `chess-set.glb` smaller (no textures).

## Edge cases and errors

- Model fails to load: tiles and placeholder pieces (toon) remain; no frame.
- The model's board node may contain several meshes: all are toonified in the frame colour.
- `OutlineEffect` outlines transparent highlight meshes unless opted out (D5).
- Pieces cloned from templates share materials (cached per colour), so cloning stays cheap.

## Affected files

- `client/src/render/palette.ts` (new: colours, `blend`, `deltaE`), `client/src/render/toon.ts` (new), `client/src/render/meshes.ts` (new: `squareCenter`, `buildBoard`, `placeholderPiece`, `playerMesh`, highlight materials moved out of `scene.ts`), and tests next to them.
- `client/src/render/scene.ts`: lights, background, fog, `OutlineEffect`, toonify model pieces / board frame on load, tiles always present, `setOpponentSide`.
- `client/src/main.ts`: `scene.setOpponentSide(...)` on `match_started`.
- `client/scripts/strip-textures.mjs` (new), `client/package.json` (`optimize:models`), `client/public/models/chess-set.glb` (regenerated).
- Docs: `docs/architecture/README.md` rendering row (in slice 3a when the new modules land, finished in slice 8); `CLAUDE.md` Vitest line (adds `client/src/render` pure-ish modules); this plan (screenshots).

## Implementation order (vertical slices)

Each slice: test first, `npm test`, `npm run build`, commit.

1. **Palette**: `palette.ts` with colours, `blend`, `deltaE`: T2, T3, T3b.
2. **Toon materials**: `toon.ts`: T4–T6.
3a. **Toon meshes**: `meshes.ts` (toon board tiles at the new height, toon placeholders, highlight materials with outline opt-out and new heights) used by `scene.ts`: T7, T8, T10.
3b. **Players by side**: `playerMesh(side)`, `setOpponentSide` (clears cached player meshes) wired from `main.ts`: T9.
4. **Model without textures**: strip script, devDependencies, `client/.gitignore`, `optimize:models`, regenerated glb: T11 (C4).
5. **Model toonified**: on load, piece templates toonified by side, board node toonified in the frame colour (C1).
6. **Lighting and palette**: lights, background, fog (C1, C2).
7. **Outlines**: `OutlineEffect` (C1–C3).
8. **Docs and screenshots** (D9).

## Screenshots (D9)

Headless Firefox (`--screenshot`) captured only an empty canvas: it fires before WebGL draws, and the board
needs two paired tabs to show pieces. Before/after screenshots and the FPS check (C1–C4) are left to the user.

