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
- Theming the arena, sky, lights, shot effects or outlines. (The menu and in-game UI were out of scope
  at first; the extension below brings their surface and brand colours in, D9.)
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
  Board preview SVG (squares, pieces and its base slab use the theme's frame colour); the preview's
  outline strokes and shadows stay fixed (`#050408`, the fixed ink); its base slab's faint stroke uses
  the theme's UI line colour (implementation note, code review: it was the last themed colour outside
  the CSS). Since the extension, also the UI colours of D9–D14.
- **D3 Applied at once**: choosing a theme recolours the Board preview and the 3D board, frame and pieces
  immediately (materials swapped, no reload). Settings is only reachable outside a match, so a running
  duel is never recoloured mid-fight; duel bodies built later use the new colours (the scene's cached
  bodies are dropped on a theme change and rebuilt from the recoloured templates).
- **D4 Settings UI**: a "Board theme" group at the top of the Settings card: one button per theme, with
  its name and a small 2×2 swatch (light / dark square, each with a dot in the white / black piece
  colour). The active one has `aria-pressed="true"` and the accent border. "Restore defaults" selects
  Crypt (with the other defaults).
- **D5 Storage**: `Settings.theme: ThemeId` in the existing `fps-chess-settings` JSON (`RANGES` becomes
  `Record<Exclude<keyof Settings, "invertY" | "theme">, …>`; every `Settings` literal gains the field:
  `DEFAULT_SETTINGS`, `menu.readSettings`, the settings tests); a missing,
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
  (D1 order), `DEFAULT_THEME_ID = "crypt"`, `themeById(id): BoardTheme` (unknown → Crypt), and
  `cssHex(n): string` (`0x739552` → `"#739552"`, for the preview). `PALETTE` keeps its non-board colours;
  its five board fields are **removed**, and every reader takes them from a theme (Crypt's values stay
  as they are, so the default look is identical). The Crypt-only "dark look" test in `palette.test.ts`
  reads `themeById("crypt")`.
  - `pieceColor(side, theme)`, `placeholderPiece(kind, color, theme)`, `duelBody(template, kind, color,
    theme)`, `buildBoard(theme)` and `boardFrameMaterial(theme)` take the theme. Every caller is updated in
    the same slice: `scene.ts` (`meshFor`, piece holders, the chess set), `main.ts`'s impact-spark colour
    on a duel body (the active theme, D8), and the existing `meshes.test.ts` calls of these functions
    (passing `themeById("crypt")`, expectations unchanged).
  - `settings.ts` imports `ThemeId` and `themeById`'s id check from `render/theme.ts`, a pure module with
    no Three.js import, so the game layer stays free of rendering code.
  - The recolouring relies on `toonMaterial`'s per-colour cache (one shared material per colour);
    `boardFrameMaterial(theme)` pushes the cached frame-colour material back in depth. T4 also checks no
    theme's frame colour equals one of its piece or square colours, so that offset never lands on a
    piece material.
  - `buildBoard(theme)` keeps today's shape: two cloned, not-outlined, behind-in-depth tile materials
    shared by the tiles (`file + rank` even = dark) and stores them as `group.userData.tileMaterials =
    { light, dark }`. `recolorBoard(board, theme)` mutates those two clones in place
    (`material.color.setHex`); it never builds new materials (which would bring outlines back).
  - `Scene`: the `theme` field is declared and initialised (Crypt) before the `tiles` field initialiser,
    which becomes `buildBoard(this.theme)`.
  - Recolouring an object swaps every mesh's material under it to `toonMaterial(color)`: that is
    `toonify(obj, color)` itself (implementation note: no separate `recolor`; T9 tests `toonify` on
    meshes that already had another colour).
  - `Scene.setTheme(theme)`: keeps `this.theme`; `recolorBoard` on the tiles; for the frame,
    `boardFrameMaterial(theme)` (pushes the cached frame-colour material back in depth, as today's call
    does) then `recolor(frame, theme.frame)`; each piece template and each placed piece holder is
    recoloured with `recolor(obj, pieceColor(side, theme))`, the side read from its key
    (`userData.pieceKey` / the template map key, `<kind>_<color>`); placeholder holders (no model yet)
    are recoloured the same way; duel bodies are dropped (`dropBodies`): `sync()` rebuilds any body it
    still needs on the next frame from the recoloured templates, so this is safe even mid-duel (in
    practice Settings is not opened during a match). `loadChessSet` and `placeholderPiece` use `this.theme`.
  - `boardSvg(flipped, theme)` takes the squares, the pieces' fills and the base slab's fill from the
    theme via `cssHex`; its outline strokes, shadows and the slab's stroke (`#050408`, `#3a3349`) stay
    fixed.
- **D8 Wiring**: `main.ts` keeps `settings` (module variable, as today); `applySettings` calls
  `scene.setTheme(themeById(next.theme))`, and the impact-spark colour reads
  `pieceColor(side, themeById(settings.theme))`. The Menu keeps the current `ThemeId` in a field, set
  from `onSettingsOpen().theme` at construction and whenever the settings screen opens, and on a theme
  button or Restore defaults. Both Board preview draws (the first draw and the flip button) pass it, so
  a flip keeps the theme. `readSettings()` includes the theme field, so a slider change never resets the
  stored theme. The theme buttons sit in a `role="group"` with `aria-label="Board theme"`; each is a
  `<button type="button">` with `aria-pressed`. Clicking one: sets the Menu's `ThemeId`, updates every
  button's `aria-pressed`, redraws the preview, then calls `h.onSettings(this.readSettings())` (which
  applies and stores it, as the sliders do). Restore defaults does the same with Crypt.

## Expected behaviours (tests)

Theme module (`client/src/render/theme.test.ts`):

- **T1** `THEMES` ids in order: `crypt, classic, forest, green, contrast`; names `Crypt, Classic, Forest,
  Green, High contrast`.
- **T2** Crypt's five colours equal today's values (`0xd8cfbd, 0x6e2a3a, 0x4a4560, 0x1c1924, 0x121018`).
- **T3** `themeById("forest").name === "Forest"`; `themeById("nope")` and `themeById("")` → Crypt.
- **T4** (D6) for every theme: the highlight, piece, white-vs-black and square-vs-square rules; the
  piece rule's outline clause compares the outline with the same square the piece is tested on.
- **T4c** no theme's frame colour equals any of its piece or square colours (the frame material's depth
  offset stays on the frame, D7). The outline in T4 is `PALETTE.outline` (`0x050408`); `theme.test.ts`
  imports `blend`, `deltaE`, `HIGHLIGHT`, `PALETTE`, `TILE_OPACITY` and `TARGET_OPACITY` from `palette`.
- **T4b** `cssHex(0x739552) === "#739552"`, `cssHex(0x0a0a0a) === "#0a0a0a"` (zero-padded).

Settings (`client/src/game/settings.test.ts`):

- **T5** `DEFAULT_SETTINGS.theme === "crypt"`; `loadSettings('{"theme":"green"}').theme === "green"`;
  `"x"`, `3`, missing → `"crypt"`; other fields unaffected; `serializeSettings` round-trips the theme.

Meshes (`client/src/render/meshes.test.ts`, no WebGL):

- **T6** `pieceColor("white", themeById("classic")) === 0xf2ead8`, black → `0x1e1712`.
- **T7** `buildBoard(themeById("green"))`: a1's tile material colour is `0x739552` (dark), b1's
  `0xebecd0` (light); `userData.tileMaterials` holds those two materials.
- **T8** `recolorBoard(board, themeById("forest"))` on a Crypt board: a1 → `0x364c3d`, b1 → `0x39734d`; the
  materials are the same objects as before, still not outlined (`userData.outlineParameters.visible ===
  false`) and behind in depth (`polygonOffset === true`).
- **T9** `recolor(group, color)`: every mesh in the group gets `toonMaterial(color)`.

The scene's `setTheme` (WebGL objects, the cached-body drop) and the Board preview DOM are checked by
hand (M2, M4); their pure parts are T6–T9 and T4b.

Menu (manual, DOM): **M1** Settings shows five theme buttons with swatches, Crypt pressed by default.
**M2** clicking Green turns the Board preview and the 3D board, frame and pieces green immediately (the
preview stays green after flipping it and after moving a slider); in the next match the board, pieces
and duel bodies are green. **M2b** change the theme with pieces on the board, both model pieces and (with the model blocked)
placeholders: all recolour. **M3** reload: Green kept. **M4** Restore defaults → Crypt
(preview and 3D). **M5** with no stored settings the game looks exactly as before.

## Edge cases

- A theme picked before the chess set model loads: `setTheme` skips the frame and the templates while
  they are null; the set is built with `this.theme` when it arrives.
- Crypt's frame colour `0x121018` equals `PALETTE.arenaSeam`; safe, because the arena seam material is a
  clone (the cached frame-colour material's depth offset does not reach it).
- `dropBodies` also clears the bodies' feel state; `sync()` recreates both on the next frame.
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

1. `theme.ts` with the five themes, `themeById`, `cssHex`, and the D6 tests for all of them (T1–T4b).
2. Settings field `theme` (T5).
3a. `PALETTE`'s board fields removed; meshes take a theme, every caller (scene, `main.ts`, tests)
   updated with Crypt (mechanical, T6, T7; no behaviour change).
3b. `recolorBoard`, `recolor` (T8, T9); scene `setTheme` and `this.theme`.
4a. `boardSvg(flipped, theme)` from the theme via `cssHex` (DOM, checked by hand).
4b. The Settings theme group, Menu state and `main.ts` wiring (M1–M5).
5. Docs: CLAUDE.md / AGENTS.md.

## Extension: the UI follows the theme (user request after the first build)

The user asked that a theme also recolour the menu and the in-game UI. Agreed in a second interview (all
answers "yes"):

- **D9 Scope** (user decision): the theme recolours the whole menu (header, cards, buttons, fields, chips,
  overlays, game over screen) and the in-game UI (player cards, status line, duel HUD, draw/resign
  buttons, toasts, modals). The 3D arena, sky, effects and square highlights stay as they are.
- **D10 Themed vs fixed UI colours** (user decision): a theme sets the surface and brand colours:
  background, panel, panel 2, line (borders), text, muted text, action (accent), action hover, text on
  the action, action edge, selection/focus, hover tint, field background, and the UI's side colours
  (`--side-white` / `--side-black`: the side dots, captured-piece glyphs and duel banner glyphs; their
  own `ui` columns, readable on the panels, D12; Crypt's equal its piece colours). Fixed in every theme:
  - the health green (`#3dffa0`, `#157a55`);
  - the value orange `--gold` (`#ffa62b`, `#9c6a0f`); every `#ffa62b` use is written `var(--gold)`;
  - a new `--danger: #ff2a4a` for errors and losses (`.m-error`, `.match-list .loss .badge`); the
    wordmark, step numbers and slider `accent-color` are brand: `var(--accent)` / `var(--m-accent)`;
  - the danger reds of the damage flash and the toast (`rgba(200,10,40,…)`, `rgba(120,14,32,…)`);
  - `#fff` (hover/strong text and text shadows) and `#000` (shadows);
  - `--ink: #050408` (outlines, shadows, translucent dimming overlays, the swatch borders: written
    `var(--ink)`); `--m-accent-ink` stays themed (accentInk);
  - the shotgun crosshair ring literal `rgba(230,224,238,.85)` (the default crosshair dot and the hit
    colour already use `var(--text)` / `var(--accent)` and follow the theme);
  - `#9c6a0f` (the gold's dark edge) stays a literal;
  - the sky tint `#1d1233` in the board card gradient (its other stops become `var(--m-card)` /
    `var(--m-bg)`).
- **D11 UI colours per theme** (user decision; may be nudged to pass D12):

  | theme | bg | panel | panel2 | line | text | muted | accent | accentHi | accentInk | accentEdge | focus | hover | field | sideWhite | sideBlack |
  |---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
  | crypt | 0b0a10 | 15121c | 1f1a29 | 3a3349 | e6e0ee | 9a90ad | ff2a4a | ff5068 | 050408 | a3142c | 2ad8ff | 2a1f2e | 0e0c14 | d8cfbd | 6e2a3a |
  | classic | 1b1510 | 261d16 | 33271d | 5a4632 | f0e6d6 | b3a08a | c8832a | dc9a45 | 120c06 | 8a5a1c | f0d68a | 3a2c20 | 140f0b | f2ead8 | 8a6a52 |
  | forest | 0c140f | 14201a | 1c2c23 | 36503f | e4efe6 | 94ab9b | e07a3a | ee9358 | 0c0804 | 9c4f22 | 9fe07a | 233629 | 0a110d | f0ecd8 | b0563a |
  | green | 312e2b | 262421 | 3c3a37 | 4b4845 | ffffff | bababa | 81b64c | 95c95f | 0e1a05 | 5d8a32 | f6e65a | 45423e | 211f1d | f9f9f9 | 8b8987 |
  | contrast | 000000 | 111111 | 1e1e1e | ffffff | ffffff | d6d6d6 | ffb000 | ffc640 | 000000 | b37b00 | 00e5ff | 2a2a2a | 000000 | ffffff | ffb000 |

  Column → CSS variables (`uiVars`): bg → `--bg`, `--m-bg`; panel → `--panel`, `--m-header`, `--m-card`;
  panel2 → `--panel-2`, `--m-card-2`; line → `--line`, `--m-line`; text → `--text`, `--m-text`; muted →
  `--muted`, `--m-muted`; accent → `--accent`, `--m-accent`; accentHi → `--m-accent-hi`; accentInk →
  `--m-accent-ink`; accentEdge → `--m-accent-edge`; focus → `--accent-2`, `--m-focus`, `--m-eyebrow`;
  hover → `--hover`; field → `--input-bg`, `--m-field`; sideWhite → `--side-white`; sideBlack →
  `--side-black`. Not set by `uiVars` (fixed in `:root`): `--ink`, `--gold`, `--danger`, `--cut`,
  `--cut-sm`, `--m-font`.

  Crypt's row is exactly today's `:root` values.
- **D12 Readability guard** (user decision), `theme.test.ts` for every theme, WCAG 2 contrast ratio
  (relative luminance): text and muted text on bg, panel, panel2, hover and field ≥ 4.5; accentInk on
  accent and on accentHi ≥ 4.5; focus against panel and panel2 ≥ 3; accent against bg ≥ 3 (accent is
  also used as text: wordmark, step numbers). The UI side colours: ΔE ≥ 30 against panel and panel2,
  and white vs black side ΔE ≥ 30. Not guarded (accepted): `--m-accent-hi` as text (hover only), the
  derived pressed-chip text, and `--line` against the panels (a subtle border by design, ~1.7–1.9:1).
- **D13 Applied at once** (user decision): `theme.ts` gains `ui` per theme and a pure `uiVars(theme):
  Record<string, string>` (CSS custom property name → `#rrggbb`). `main.ts` applies it on
  `document.documentElement.style` in `applySettings`, which runs at module start (before the scene and
  menu are built; the UI part touches only `document.documentElement`), so a returning player's first painted
  frame is themed except for any paint before the module runs (accepted: "where possible"). Picking a
  theme recolours the open menu live; Restore defaults reapplies Crypt's variables (through the same
  `onSettings` → `applySettings` path).
- **D14 The CSS uses only variables**: in `client/index.html`, every surface/brand colour (outside the
  `:root` block that defines the Crypt defaults) is a `var(--…)`. Today's derived tints become
  `color-mix(in srgb, …)` of variables, with ratios chosen so Crypt lands within 4/255 per channel of
  today's literal (visually identical): the pressed-chip background `#122a33` →
  `color-mix(in srgb, var(--m-focus) 14%, var(--m-field))`, the pressed-chip text `#bff4ff` →
  `color-mix(in srgb, var(--m-focus) 30%, #fff)`, `#7fe8ff` → `color-mix(in srgb, var(--m-focus) 60%,
  #fff)`, the hover border `#5a4f6e` → `color-mix(in srgb, var(--m-line) 66%, var(--m-muted))`. The
  browser baseline for `color-mix` (all current browsers since 2023) is accepted; checked by hand (M6). The translucent surfaces (alpha `.82` → `82%`): `rgba(5,4,8,a)` →
  `color-mix(in srgb, var(--ink) a%, transparent)`, `rgba(11,10,16,a)` / `rgba(21,18,28,a)` /
  `rgba(31,26,41,a)` → bg / panel / panel 2 the same way, the side-black glyph glow →
  `color-mix(in srgb, var(--side-black) 90%, transparent)`). Raw `#e6e0ee` → `var(--text)` (or
  `--m-text`), `#9a90ad` → muted, `#3a3349` → line, `#2ad8ff` → focus/`--accent-2`, `#1f1a29` → panel 2,
  `#15121c` → panel, `#0b0a10` → bg, `#2a1f2e` → hover, `#0e0c14` → field, `#ff5068` → accent hi,
  `#a3142c` → accent edge, `#d8cfbd` / `#6e2a3a` → side vars; inside the menu (`.m-…`, `#m-…`) the
  `--m-…` names, elsewhere the plain ones. The two variable sets both stay; `uiVars` sets both.

Expected behaviours (extension):

- **U1** every theme has all 15 `ui` colours; Crypt's equal today's `:root` values (the table's first row).
- **U2** (D12) the contrast rules for every theme.
- **U3** `uiVars(themeById("green"))` is exactly the 26 names of D11's mapping (asserted as a name set), e.g. `--bg` and `--m-bg` →
  `#312e2b`, `--accent` and `--m-accent` → `#81b64c`, `--accent-2`, `--m-focus` and `--m-eyebrow` →
  `#f6e65a`, `--m-accent-hi` → `#95c95f`, `--m-accent-edge` → `#5d8a32`, `--side-black` → `#8b8987`.
- **U3b** (golden) `uiVars(themeById("crypt"))` equals the values those names have in `index.html`'s
  `:root` block today (read from the file), so Crypt is unchanged.
- **U4** in `index.html`'s `<style>` block outside `:root` (and in inline `style=` attributes), every colour
  literal (`#hex`, `rgb(`/`rgba(`, `hsl(`, and the operands of `color-mix`) is in the fixed list of D10:
  `#fff`, `#000`, `#3dffa0`, `#157a55`, `#9c6a0f`, `#1d1233`, `rgba(200, 10, 40, …)`,
  `rgba(120, 14, 32, …)`, `rgba(230, 224, 238, …)`, `transparent`; and every `var(--x)` used without a
  fallback is defined in `:root` (`var(--p, 0)` is a runtime property set from the HUD, exempt by its
  fallback). Only declaration values are scanned (after `:` up to `;` or `}`), so `#id` selectors never
  match; a `#hex` is 3, 4, 6 or 8 hex digits. U3b and U4 live in `client/src/render/uiTheme.test.ts`,
  which reads `../../index.html` with `readFileSync`; the `:root` block is parsed as `--name: value;`
  pairs (comments skipped). U4 is added in slice 7b, when it can pass.
- Manual: **M6** each theme recolours the menu live, and the in-game cards and duel HUD in a match; **M7**
  Crypt looks as before (exact for every variable, U3b; the four derived tints within 4/255).

Slices (extension):

6. `ui` colours per theme, `uiVars`, U1–U3, U3b.
7a. `index.html`: `:root` gains `--danger`; `--danger`, `--ink` and `--gold` uses; the in-game
   surfaces and translucents (above the menu CSS) to variables.
7b. `index.html`: the menu CSS (`.m-…`, `#m-…`, chips, theme buttons, graph); U4 added and green; Crypt
   unchanged by eye.
8. `main.ts`: `applySettings` applies `uiVars` on `document.documentElement` (it already runs at module
   start, before the menu exists; Restore defaults goes through it, no extra code); M6, M7.
9. Docs: the **Board theme** glossary entry reworded (it also sets the UI's surface and brand colours;
   _Avoid_ note kept); CLAUDE.md / AGENTS.md summary and unit-test list (`uiVars`), kept identical.

Implementation notes (code review of the extension): `applyUiVars(style, theme)` in `theme.ts` does the
`setProperty` loop so it is tested with a stub; extra tests pin `--danger`/`--ink`/`--gold`, check the
four derived tints in Crypt and the `color-mix` syntax, and white hover text on the hover and card
surfaces (≥ 4.5:1).

## Extension 2: the 3D world follows the theme (user request)

The user asked that the 3D assets change colour too. Agreed (all answers "yes"):

- **D15 Scope** (user decision): a theme also sets the background and fog, the sky dome (top and
  horizon), the arena (the blockout and the generated placeholder model by role colours: floor, wall,
  cover, trim, seam; the real kit arenas by a tint, D15b) and the four lights (sky fill, ground fill,
  key, rim). Fixed in every theme: square highlights, shot
  effects (`EFFECTS`), outlines (`PALETTE.outline`), the guns' colours, the brazier's glow.
- **D15b Kit arenas are tinted** (user decision, plan review found the real arenas use kit materials
  with authored colours, not role names): each theme has a `kitTint` (colour, strength); every
  non-emissive kit material's authored colour becomes `blend(tint, authored, strength)` (the repo's
  `blend`), so brick still differs from stone. Crypt: strength 0 (exactly today). Classic `b08a58` at
  0.35, Forest `3f6a3a` at 0.35, Green `c0c0b8` at 0.40, High contrast `808080` at 0.35. Emissive
  materials (the spectral flame) are untouched. Role-named materials (the placeholder) keep their
  role colours.
- **D16 World colours per theme** (user decision; nudged until D17 passes). `world` columns `bg skyTop
  skyHorizon floor wall cover trim seam skyFill groundFill key rim`:

  | theme | bg | skyTop | skyHorizon | floor | wall | cover | trim | seam | skyFill | groundFill | key | rim |
  |---|---|---|---|---|---|---|---|---|---|---|---|---|
  | crypt | 0b0a10 | 1d1233 | 0b0a10 | 24212e | 2b2636 | 4b4560 | 3a3448 | 121018 | 6a5f90 | 120e18 | ffe6d0 | 3ad6ff |
  | classic | 1a1410 | 3a2a1c | 1a1410 | 5c4c3c | 655340 | 9a8268 | 7a6550 | 2a2018 | 8a7560 | 1a120c | fff0d8 | ffb060 |
  | forest | 0b140e | 14301e | 0b140e | 22301f | 2b3a2a | 4f6a4a | 3c5039 | 0e170f | 6a9070 | 0e1610 | fff4d6 | b8ff7a |
  | green | 262421 | 4a5a6e | 262421 | 706c65 | 7a766f | a5a098 | 8e8a82 | 45423e | 9aa6b4 | 22201e | ffffff | 81b64c |
  | contrast | 000000 | 101010 | 000000 | 1c1c1c | 2a2a2a | 6a6a6a | 444444 | 000000 | 808080 | 101010 | ffffff | 00e5ff |

  Crypt's row is exactly today's `PALETTE` / `LIGHTS` values, which move into the Crypt theme
  (`PALETTE` keeps only `outline`; `LIGHTS` goes away; both in the last slice, after every reader moved).
  The fog colour is `bg`; in every theme `bg` equals `skyHorizon` (no seam at the horizon).
- **D17 Guards** (user decision), `theme.test.ts` for every theme: seam darker than floor and wall <
  trim < cover in lightness (the existing arena-model D7 rule); every `EFFECTS` colour against floor and
  wall ΔE ≥ 30 (smoke and dust ≥ 15); both sides' piece colours against floor, wall and cover ΔE ≥ 25
  (the opponent's duel body is never camouflaged); `bg === skyHorizon`. Kit arenas (D15b): for each
  non-emissive kit colour of the shipped crypt and courtyard models (read from the `.glb` files, sRGB),
  the nearer side's piece colour is no closer to the tinted colour than Crypt's pieces are to the
  untinted one, capped at 25: `min(ΔE(white, tinted), ΔE(black, tinted)) ≥ min(25, Crypt's same min on
  the authored colour)` (a theme never makes a body harder to see than today). The Crypt-only "dark
  look" checks in `palette.test.ts` read Crypt's world colours.
- **D18 Timing** (user decision): `Scene.setTheme` sets the background and fog colour, repaints the sky
  dome (it keeps its mesh: `paintSky(dome, theme)` rewrites the vertex `color` attribute and sets
  `needsUpdate`; `skyDome(theme, radius = 400)` builds and paints it), and sets the four lights'
  colours, at once. The arena takes the theme when it is built for a duel: `buildArena(arena, theme)`
  and `buildArenaModel(root, theme)`; the seam material is cached per colour (a map, not one module
  value). `setTheme` forgets the current arena name so a later duel in the same arena (also after a
  rejoin, which calls `setArena`) rebuilds it with `this.theme`. Settings is not reachable mid-duel; a
  kit load still in flight when the theme changes is discarded by its `isCurrent` check.

Expected behaviours (extension 2):

- **W1** every theme has all 12 `world` colours; Crypt's equal today's values (the table's first row).
- **W2** (D17) the guards for every theme.
- **W3** `buildArena(arena, themeById("green"))`: the floor material colour is `0x706c65`, wall boxes
  `0x7a766f`, cover boxes `0xa5a098`.
- **W4** `buildArenaModel(root, themeById("forest"))`: role meshes get floor `0x22301f`, wall `0x2b3a2a`,
  cover `0x4f6a4a`, trim `0x3c5039`, seam `0x0e170f` (the seam still not outlined and pulled forward).
- **W5** `skyDome(theme)`: its top vertex is the theme's `skyTop`, a horizon vertex its `skyHorizon`;
  `paintSky(dome, otherTheme)` repaints the same mesh to the other theme's colours.
- **W6** a kit-named material (`"Brick • fired clay 1"`, `0x995545`) in `buildArenaModel(root, classic)`
  becomes `toonMaterial(blend(0xb08a58, 0x995545, 0.35))`; in Crypt it stays `0x995545`; an emissive
  material keeps its glow; Crypt and Classic give different material instances.
- **W7** (D17 kit guard) for every theme, over the shipped models' kit colours (test in
  `client/scripts`, which already reads the `.glb` files).
- Manual: **M8** each theme recolours the backdrop live in the menu, and the arena in the next duel;
  Crypt looks as before.

Slices (extension 2):

10. `world` colours and `kitTint` per theme, W1, W2 (Crypt's world checked equal to today's `PALETTE` /
    `LIGHTS`, which stay for now).
11. `buildArena`, `buildArenaModel` (roles and kit tint), `skyDome` / `paintSky` take the theme (W3–W6);
    their callers and tests (`meshes.test.ts`, `arenaModel.ts` / its test) updated; W7.
12. `Scene.setTheme` recolours background, fog, sky and lights, forgets the arena name; the scene's
    constructor reads the theme; `PALETTE`'s world fields and `LIGHTS` removed, `palette.test.ts`
    repointed to Crypt; M8.
13. Docs: the **Board theme** glossary entry names the 3D world (background, sky, arena, lights);
    CLAUDE.md / AGENTS.md together.

Implementation notes (extension 2 plan review, approved): one exported `kitColor(authored, theme)` in
`theme.ts` (`blend(tint, authored, strength)`, `strength 0` returns `authored` exactly; Crypt's
`kitTint = { color: 0x000000, strength: 0 }`) is used by `arenaMaterial` and by W7; W7 converts the
`.glb` linear factors to sRGB the way `THREE.Color.getHex` does. `arenaMaterial`'s fallback (no colour)
is `theme.world.cover`, untinted. `paintSky` normalises by the geometry's `radius` parameter and
`skyDome` calls it. `Scene` keeps the dome, the hemisphere light and the key and rim lights as fields and
sets `scene.fog.color` with the background. `loadArenaModel` takes the theme. An arena already built is
not recoloured by `setTheme` (Settings is unreachable mid-duel).
Code review of extension 2 (approved): `setTheme` returns early when the theme is unchanged (every
settings change calls it); extra tests for `loadArenaModel` in a non-Crypt theme and the untinted cover
fallback. The scene's live recolour stays a manual check (M8): it needs WebGL.
