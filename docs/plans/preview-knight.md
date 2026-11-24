# Plan: a horse-head knight in the Board preview, facing its opponent

Issue: #53. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Board preview**, **Board theme**, **Menu**), plan
[menu-redesign](menu-redesign.md) D8 (pure geometry in `boardPreview.ts`, drawn by `boardSvg.ts`, checked by eye: M1),
[board-themes](board-themes.md) D7 (preview colours).
Qn = the grilling questions (all answered "yes"); Rn = plan-review findings.

## Goal

The knight in the menu's **Board preview** reads as a knight: a side-view horse head, and every knight faces its
opponent across the board, turned or not.

## Out of scope

The other five heads (unchanged, byte for byte); the 3D board and duel pieces; the base shared by every preview piece, and the
other pieces' stem and collar; an eye colour that adapts to dark pieces (Q4: the eye uses the outline colour like every other
detail); any new glossary term or ADR (cosmetic, easy to reverse).

## Decisions

| # | Decision |
| --- | --- |
| D1 | **Shape** (Q1, then the user's review of the first build: "match the 3D model"): the knight is the side silhouette of the chess set's knight (`client/public/models/chess-set.glb`, `piece_knight_white`; its long axis is model z), traced once and stored as 28 points in `pieceHeads.ts`: per 1/98 of its height, the triangles clipped to the band give the left and right extents along z; the outline runs up the left edge from just above the base's rim (17% of the height), over the top and down the right edge, simplified (Ramer–Douglas–Peucker, 0.35 units) and rounded to 0.1. Scale: 53 preview units per model height, feet at y = 4 (the base's bottom), so the top is at y = −49 (`HEIGHT.knight`) and the base is ≈ 13 wide as drawn. Like the model, it has **no stem and no collar**: the traced body (neck, mane, ear, forehead, muzzle at x ≈ 17, the notch under the jaw, chest) stands directly on the shared base. An eye (kept for readability; the model has none): a circle at `(3, −38)`, radius 1.3, in the outline colour (`LINE`), no stroke. The first build's hand-drawn small head on a stem was rejected. |
| D2 | **Facing** (Q2): `PreviewPiece` gains `facing: 1 \| -1` (1 = the head looks towards +x on screen). A piece faces the opponent's side: `facing = (white ? 1 : -1) * (flipped ? -1 : 1)`. Unturned, white (near, bottom) looks right, towards black's side up and to the right; turned, both swap. Every piece gets it; only the knight's drawing uses it. |
| D3 | **Pure heads** (Q3): new `client/src/ui/pieceHeads.ts` exports `headPath(kind: PieceKind, top: number, facing: 1 \| -1): string` (the SVG path `d` of a kind's head) and `KNIGHT_EYE = { x: 3, y: -38, r: 1.3 }` (the eye in the piece's frame, before mirroring). The five other kinds' paths move there verbatim and ignore `facing` (they are symmetric). The knight's path is D1's points with every x multiplied by `facing` (y untouched), joined with `L`; it ignores `top` (it is the whole body). Paths are built from numbers, formatted with JS default number-to-string (as today's template strings). |
| D4 | **Drawing**: `pieceSvg` in `boardSvg.ts` uses `headPath(p.kind, top, p.facing)`; for a knight it skips the stem and collar and also appends to the `body` group, after the head path, the eye circle at `(KNIGHT_EYE.x * p.facing, KNIGHT_EYE.y)` with `fill = LINE` and `stroke = "none"` set explicitly (the group sets a stroke), R4. |
| D5 | **Docs**: this plan. `docs/game-design.md` / GLOSSARY unchanged (decoration). |

## Expected behaviours (tests)

`client/src/ui/boardPreview.test.ts`:

- B6 (D2): unturned, every white piece has `facing` 1 and every black piece −1; turned, white −1 and black 1.
- B7 (D2, independent of the formula): each knight faces the other side's knights on screen: `sign(mean x of the opposing knights − knight.x)` equals its `facing`, unturned and turned.

`client/src/ui/pieceHeads.test.ts` (paths parsed into points: every number pair after `M`/`L`/`Q`, `Q` control points included):

- P1 (D3): for pawn, rook, bishop, queen and king, `headPath(kind, -39, 1)` and `headPath(kind, -39, -1)` both equal today's string for `top = -39` and for `top = -19` (R5) (literal strings copied from `boardSvg.ts` at the start of this plan, so the move is byte-exact).
- P2 (D1): the knight facing 1: every point has `|x| ≤ 18` and `y ≤ −4`; its top is at `y = −49`; the points near the base (`y > −6`) are within `|x| ≤ 13`; the right-most point (muzzle) has `x ≥ 15` and `−34 < y < −22`; the left-most (nape) has `x ≤ −13`; within 8 units below the muzzle the outline comes back in by more than 8 (the notch under the jaw).
- P3 (D3): the knight facing −1 has the same points as facing 1 with x negated, in the same order (same y's); zeros compared with `+0` normalisation (`x + 0`), R2.
- P4 (D1): the knight's outline does not cross itself: no two non-adjacent straight segments of its polygon (control points treated as vertices) intersect; the polygon is closed (the last point and the first are adjacent, the `Z` edge); segments sharing only an endpoint do not count (R3).
- P5 (D1): the eye `(3, −38)` lies inside the knight's polygon facing 1, `(−3, −38)` inside it facing −1, and above the muzzle (`y < −34`).

By eye (M1 of menu-redesign): the Play page at 1280 px and 375 px, unturned and turned, in two Board themes: knights read as horses, both sides' knights look at each other, and the knight (taller and wider than the old head: muzzle out to x ≈ 17) does not clash with the pieces around it (R6). Done: rendered unturned and turned; it overlaps the pawn behind it a little, like the other tall pieces.

## Edge cases

- `facing` only mirrors x about the piece's own axis; the piece's position is unchanged.
- A dark theme's black knight shows its eye in the outline colour, faintly (accepted, Q4).

## Affected files and interfaces

- `client/src/ui/boardPreview.ts`: `PreviewPiece.facing`; tests B6–B7 (B1–B5, B4b exist); other `PreviewPiece` users compile unchanged (R7).
- New `client/src/ui/pieceHeads.ts` (+ `pieceHeads.test.ts`): `headPath`, `KNIGHT_EYE`.
- `client/src/ui/boardSvg.ts`: uses `headPath`; draws the knight's eye.

## Implementation order

1. `facing` in the preview geometry (B6, B7).
2. `pieceHeads.ts` with today's heads moved verbatim (P1), `boardSvg.ts` using it.
3. The horse head and its mirroring (P2–P5), the eye in `boardSvg.ts`; check by eye.
