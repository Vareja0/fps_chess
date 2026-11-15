// Small pure helpers on squares and boards.
import type { Board, Color, Square } from "../net/protocol";

export const sameSquare = (a: Square, b: Square) => a.file === b.file && a.rank === b.rank;

export const squareKey = (s: Square) => `${s.file},${s.rank}`;

/** "d5": file letter and rank number. */
export const squareName = (s: Square) => `${"abcdefgh"[s.file]}${s.rank + 1}`;

/** Where the king of `color` stands, or null if it is not on the board. */
export function kingSquare(board: Board, color: Color): Square | null {
  for (let rank = 0; rank < 8; rank++)
    for (let file = 0; file < 8; file++) {
      const p = board[rank][file];
      if (p && p.kind === "king" && p.color === color) return { file, rank };
    }
  return null;
}
