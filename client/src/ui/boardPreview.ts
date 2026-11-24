// The Play page's **Board preview** geometry (plan menu-redesign D8): an
// isometric picture of the starting position. Pure, so tested in node;
// `menu.ts` draws it as SVG.
import type { PieceKind } from "../net/protocol";

/** The SVG view box the points live in. */
export const PREVIEW_VIEWBOX = "0 0 740 570";

export interface PreviewSquare {
  /** The projections of corners (c, r), (c+1, r), (c+1, r+1), (c, r+1), in that order. */
  points: [number, number][];
  dark: boolean;
}

export interface PreviewPiece {
  kind: PieceKind;
  white: boolean;
  /** Where the piece stands (its square's centre). */
  x: number;
  y: number;
  height: number;
  /** Which way a side-on head looks on screen: 1 towards +x, -1 towards -x; always the other side's half. */
  facing: 1 | -1;
}

const BACK_ROW: readonly PieceKind[] = ["rook", "knight", "bishop", "queen", "king", "bishop", "knight", "rook"];
const HEIGHT: Record<PieceKind, number> = { pawn: 31, rook: 49, knight: 49, bishop: 49, queen: 62, king: 62 };

/**
 * The board, turned 180° when `flipped` (through the projection: pieces stay
 * upright). `squares[r * 8 + c]` is square (c, r); pieces come back to front.
 */
export function boardPreview(flipped: boolean): { squares: PreviewSquare[]; pieces: PreviewPiece[] } {
  const project = (c: number, r: number): [number, number] => {
    const [a, b] = flipped ? [8 - c, 8 - r] : [c, r];
    return [370 + (a - b) * 37, 135 + (a + b) * 19];
  };
  const squares: PreviewSquare[] = [];
  for (let r = 0; r < 8; r++) {
    for (let c = 0; c < 8; c++) {
      squares.push({ points: [project(c, r), project(c + 1, r), project(c + 1, r + 1), project(c, r + 1)], dark: (c + r) % 2 === 1 });
    }
  }
  const pieces: PreviewPiece[] = [];
  const row = (r: number, white: boolean, kinds: readonly PieceKind[]) => {
    // Unturned, black's half is up and to the right of white's (plan preview-knight D2).
    const facing: 1 | -1 = white !== flipped ? 1 : -1;
    kinds.forEach((kind, c) => {
      const [x, y] = project(c + 0.5, r + 0.5);
      pieces.push({ kind, white, x, y, height: HEIGHT[kind], facing });
    });
  };
  const pawns: PieceKind[] = Array(8).fill("pawn");
  row(0, false, BACK_ROW);
  row(1, false, pawns);
  row(6, true, pawns);
  row(7, true, BACK_ROW);
  pieces.sort((p, q) => p.y - q.y || p.x - q.x);
  return { squares, pieces };
}
