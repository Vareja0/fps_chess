# Plan: a horse-head knight in the Board preview, facing its opponent

Issue: #53. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Board preview**, **Board theme**, **Menu**), plan
[menu-redesign](menu-redesign.md) D8 (pure geometry in `boardPreview.ts`, drawn by `boardSvg.ts`, checked by eye: M1),
[board-themes](board-themes.md) D7 (preview colours).
Qn = the grilling questions (all answered "yes"); Rn = plan-review findings.

## Goal

The knight in the menu's **Board preview** reads as a knight: a side-view horse head, and every knight faces its
opponent across the board, turned or not.

## Out of scope

The other five heads (unchanged, byte for byte); the 3D board and duel pieces; the body, base and collar shared by
every preview piece; an eye colour that adapts to dark pieces (Q4: the eye uses the outline colour like every other
detail); any new glossary term or ADR (cosmetic, easy to reverse).

## Decisions

| # | Decision |
| --- | --- |
| D1 | **Shape** (Q1): the knight's head, facing right (`facing = 1`), with `t` = the collar's y (`top` in `boardSvg.ts`, `−h + 10`), is the closed path `M-8 t L-8 t-10 Q-7 t-20 -2 t-24 L0 t-28 L2 t-22 Q7 t-20 10 t-13 L10 t-10 Q8 t-8 4 t-10 L1 t-9 Q3 t-4 6 t Z` (neck back, mane curve, ear tip at `t-28`, forehead, muzzle front at x = 10, chin notch, throat back to the collar), plus an eye: a circle at `(2, t-18)`, radius 1.2, filled with the outline colour (`LINE`), no stroke. Piece height (`HEIGHT.knight` 49) unchanged. |
| D2 | **Facing** (Q2): `PreviewPiece` gains `facing: 1 \| -1` (1 = the head looks towards +x on screen). A piece faces the opponent's side: `facing = (white ? 1 : -1) * (flipped ? -1 : 1)`. Unturned, white (near, bottom) looks right, towards black's side up and to the right; turned, both swap. Every piece gets it; only the knight's drawing uses it. |
| D3 | **Pure heads** (Q3): new `client/src/ui/pieceHeads.ts` exports `headPath(kind: PieceKind, top: number, facing: 1 \| -1): string` (the SVG path `d` of a kind's head) and `KNIGHT_EYE = { x: 2, dy: -18, r: 1.2 }` (the eye, before mirroring). The five other kinds' paths move there verbatim and ignore `facing` (they are symmetric). The knight's path is D1 with every x multiplied by `facing` (y untouched). Paths are built from numbers, formatted with JS default number-to-string (as today's template strings). |
| D4 | **Drawing**: `pieceSvg` in `boardSvg.ts` uses `headPath(p.kind, top, p.facing)`; for a knight it also appends to the `body` group, after the head path, the eye circle at `(KNIGHT_EYE.x * p.facing, top + KNIGHT_EYE.dy)` with `fill = LINE` and `stroke = "none"` set explicitly (the group sets a stroke), R4. |
| D5 | **Docs**: this plan. `docs/game-design.md` / GLOSSARY unchanged (decoration). |

## Expected behaviours (tests)

`client/src/ui/boardPreview.test.ts`:

- B6 (D2): unturned, every white piece has `facing` 1 and every black piece −1; turned, white −1 and black 1.
- B7 (D2, independent of the formula): each knight faces the other side's knights on screen: `sign(mean x of the opposing knights − knight.x)` equals its `facing`, unturned and turned.

`client/src/ui/pieceHeads.test.ts` (paths parsed into points: every number pair after `M`/`L`/`Q`, `Q` control points included):

- P1 (D3): for pawn, rook, bishop, queen and king, `headPath(kind, -39, 1)` and `headPath(kind, -39, -1)` both equal today's string for `top = -39` and for `top = -19` (R5) (literal strings copied from `boardSvg.ts` at the start of this plan, so the move is byte-exact).
- P2 (D1): the knight at `top = -39`, facing 1: every point has `|x| ≤ 11`; its height (`top` − min y) is between 22 and 30; the highest point (ear) is in the left half (`x ≤ 2`) and the right-most point (muzzle, x = 10) is below the ear (larger y) by at least 10, i.e. it looks right.
- P3 (D3): the knight facing −1 has the same points as facing 1 with x negated, in the same order (same y's); zeros compared with `+0` normalisation (`x + 0`), R2.
- P4 (D1): the knight's outline does not cross itself: no two non-adjacent straight segments of its polygon (control points treated as vertices) intersect; the polygon is closed (the last point and the first are adjacent, the `Z` edge); segments sharing only an endpoint do not count (R3).
- P5 (D1): the eye `(2, top-18)` lies inside the knight's polygon facing 1 (point-in-polygon, control points as vertices), and `(-2, top-18)` inside it facing −1.

By eye (M1 of menu-redesign): the Play page at 1280 px and 375 px, unturned and turned, in two Board themes: knights read as horses, both sides' knights look at each other, and the taller head (ear at `t-28`, was `t-22`) does not clash with the pieces behind (R6).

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
