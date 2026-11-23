# Board themes (#49)

Glossary: **Board theme** (new), **Board preview**, **Menu**. ADRs: none (client rendering and a local
setting; nothing hard to reverse). Earlier plans relied on: interface D5 (local settings, validated per
field), menu-redesign D8/D9b (board preview in the game's colours), #32 (the dark look).

## Goal

The player picks a **Board theme** in Settings from five presets; the board squares, the frame, both
sides' pieces (on the board and as duel bodies) and the Board preview use it. The choice is kept on the
device. The default theme looks exactly like today.

## Out of scope

- Free colour pickers.
- Theming the highlights (check, selected, last move, targets): fixed in every theme (D1).
- Theming the arena, sky, lights, shot effects, outlines, or the menu/site UI.
- Syncing the choice to an account.

## Decisions

- **D1 Themes, highlights fixed** (user decision): five presets; the highlight colours (`HIGHLIGHT`) are
  the same in every theme, so each theme's colours are chosen to pass the visibility rules (D6). Exact
  values (`0xRRGGBB`, `whitePiece` / `blackPiece` / `lightSquare` / `darkSquare` / `frame`):
  - **Crypt** (`crypt`, default): `d8cfbd` / `6e2a3a` / `4a4560` / `1c1924` / `121018`: today's values, unchanged.
  - **Classic** (`classic`): `f2ead8` / `1e1712` / `73675c` / `664729` / `2e2015`.
  - **Forest** (`forest`): `f0ecd8` / `4a1d0f` / `39734d` / `364c3d` / `1a2a1e`.
  - **Green** (`green`; the familiar green-and-cream online board, user request; not named after any
    site): `f9f9f9` / `312e2b` / `ebecd0` / `739552` / `302e2b`.
  - **High contrast** (`contrast`): `ffffff` / `ffb000` / `5a5a5a` / `1a1a1a` / `0a0a0a`.
  Order in Settings: Crypt, Classic, Forest, Green, High contrast. Square and piece values may be nudged
  during implementation only if a D6 test fails, keeping each theme's character; the change is recorded
  here.
- **D2 What a theme colours**: board squares, the board frame (the model board), the pieces on the board
  (the chess set templates and placed pieces), the duel bodies (built from the same templates) and the
  Board preview SVG (squares, pieces and its base slab use the theme's frame colour). Nothing else.
- **D3 Applied at once**: choosing a theme recolours the Board preview and the 3D board, frame and pieces
  immediately (materials swapped, no reload). Settings is only reachable outside a match, so a running
  duel is never recoloured mid-fight; duel bodies built later use the new colours (the scene's cached
  bodies are dropped on a theme change and rebuilt from the recoloured templates).
- **D4 Settings UI**: a "Board theme" group at the top of the Settings card: one button per theme, with
  its name and a small 2×2 swatch (light / dark square, each with a dot in the white / black piece
  colour). The active one has `aria-pressed="true"` and the accent border. "Restore defaults" selects
  Crypt (with the other defaults).
- **D5 Storage**: `Settings.theme: ThemeId` in the existing `fps-chess-settings` JSON; a missing,
  unknown or non-string value loads as `crypt` (per-field fallback, like the other fields).
- **D6 Visibility rules for every theme** (`client/src/render/theme.test.ts`, looping over all themes):
  - each highlight tint over each square: ΔE ≥ 30 (as today);
  - each piece on each square: ΔE ≥ 30, **or** ΔE ≥ 15 when the piece outline (`PALETTE.outline`) differs
    from that square by ΔE ≥ 50 (user decision: our pieces are outlined, like online boards' pieces);
  - white vs black pieces: ΔE ≥ 50 (as today);
  - light vs dark squares: ΔE ≥ 15 (new: the checkerboard reads).
  The "dark look" lightness limits (#32) stay in `palette.test.ts` for the Crypt colours only.
- **D7 Code shape**: a pure module `client/src/render/theme.ts`: `type ThemeId`, `interface BoardTheme {
  id; name; whitePiece; blackPiece; lightSquare; darkSquare; frame }`, `THEMES: readonly BoardTheme[]`
  (D1 order), `DEFAULT_THEME_ID = "crypt"`, `themeById(id): BoardTheme` (unknown → Crypt). `PALETTE`
  keeps its non-board colours; its five board fields are removed and read from the theme (Crypt's values
  stay as they are, so the default look is identical). `pieceColor(side, theme)`, `buildBoard(theme)`,
  `boardFrameMaterial(theme)` take the theme. A pure `recolorBoard(board, theme)` sets the two tile
  materials' colours; `recolor(obj, color)` swaps every mesh's material to `toonMaterial(color)` (the same
  as `toonify`). `Scene.setTheme(theme)` keeps `this.theme`, recolours tiles, frame, piece templates and
  placed pieces, and drops cached duel bodies; `loadChessSet` uses `this.theme`. `boardSvg(flipped,
  theme)` takes its colours from the theme (`#rrggbb` from the numbers).
- **D8 Wiring**: `main.ts`'s `applySettings` calls `scene.setTheme(themeById(next.theme))`. The Menu draws
  the Board preview with the current theme: initially from `onSettingsOpen().theme`, and again whenever a
  theme button or Restore defaults changes it.

## Expected behaviours (tests)

Theme module (`client/src/render/theme.test.ts`):

- **T1** `THEMES` ids in order: `crypt, classic, forest, green, contrast`; names `Crypt, Classic, Forest,
  Green, High contrast`.
- **T2** Crypt's five colours equal today's values (`0xd8cfbd, 0x6e2a3a, 0x4a4560, 0x1c1924, 0x121018`).
- **T3** `themeById("forest").name === "Forest"`; `themeById("nope")` and `themeById("")` → Crypt.
- **T4** (D6) for every theme: the highlight, piece, white-vs-black and square-vs-square rules.

Settings (`client/src/game/settings.test.ts`):

- **T5** `DEFAULT_SETTINGS.theme === "crypt"`; `loadSettings('{"theme":"green"}').theme === "green"`;
  `"x"`, `3`, missing → `"crypt"`; other fields unaffected; `serializeSettings` round-trips the theme.

Meshes (`client/src/render/meshes.test.ts`, no WebGL):

- **T6** `pieceColor("white", themeById("classic")) === 0xf2ead8`, black → `0x1e1712`.
- **T7** `buildBoard(themeById("green"))`: a1's tile material colour is `0x739552` (dark), b1's
  `0xebecd0` (light).
- **T8** `recolorBoard(board, themeById("forest"))` on a Crypt board: a1 → `0x364c3d`, b1 → `0x39734d`; the
  materials stay not-outlined and behind in depth.
- **T9** `recolor(group, color)`: every mesh in the group gets `toonMaterial(color)`.

Menu (manual, DOM): **M1** Settings shows five theme buttons with swatches, Crypt pressed by default.
**M2** clicking Green turns the Board preview green at once, and after Done and Enter arena the 3D board
and pieces are green; the duel bodies too. **M3** reload: Green kept. **M4** Restore defaults → Crypt
(preview and 3D). **M5** with no stored settings the game looks exactly as before.

## Edge cases

- A theme picked before the chess set model loads: the set is built with `this.theme` when it arrives.
- Duel bodies cached from an earlier duel are dropped on a theme change (D3).
- Corrupt storage (`"theme": 42`) → Crypt, other settings kept (T5).

## Affected files

- New: `client/src/render/theme.ts` (+ test).
- `client/src/render/palette.ts` (board fields move out), `palette.test.ts` (Crypt-only dark-look checks
  read the Crypt theme; the highlight / piece tests move to `theme.test.ts` for all themes).
- `client/src/render/meshes.ts` (+ test), `client/src/render/scene.ts`.
- `client/src/game/settings.ts` (+ test).
- `client/src/ui/boardSvg.ts`, `client/src/ui/menu.ts`, `client/index.html` (the theme group + CSS),
  `client/src/main.ts`.
- `GLOSSARY.md` (done), `CLAUDE.md` / `AGENTS.md` (the client unit test list gains `theme`; the summary
  mentions board themes).

## Slices

1. `theme.ts` with the five themes, `themeById`, and the D6 tests for all of them (T1–T4); `PALETTE`'s
   board fields read from Crypt (no behaviour change).
2. Settings field `theme` (T5).
3. Meshes take a theme; `recolorBoard`, `recolor` (T6–T9); scene `setTheme` and `this.theme`.
4. Board preview from the theme; the Settings theme group; wiring in `main.ts` and the Menu (M1–M5).
5. Docs: CLAUDE.md / AGENTS.md.
