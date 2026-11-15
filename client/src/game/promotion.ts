// Which pieces a pawn may promote to on a given move. Pure.
import type { ChessMove, PieceKind, Square } from "../net/protocol";
import { sameSquare as same } from "./board";

const ORDER: PieceKind[] = ["queen", "rook", "bishop", "knight"];

/** Promotion pieces legal for `from`→`to`, queen first; `[]` if none. */
export function promotionOptions(legalMoves: ChessMove[], from: Square, to: Square): PieceKind[] {
  const kinds = legalMoves
    .filter((m) => same(m.from, from) && same(m.to, to) && m.promotion !== null)
    .map((m) => m.promotion);
  return ORDER.filter((k) => kinds.includes(k));
}
