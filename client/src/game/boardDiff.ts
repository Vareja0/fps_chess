// Which pieces visibly moved between two boards, for animation (plan D6).
// Pure. Anything not clearly one move (or castling) returns [] and snaps.
import type { Board, Piece, Square } from "../net/protocol";
import { squareKey } from "./board";

export interface PieceMove {
  piece: Piece;
  from: Square;
  to: Square;
}

const samePiece = (a: Piece | null, b: Piece | null) =>
  !!a && !!b && a.color === b.color && a.kind === b.kind;

function squares(): Square[] {
  const out: Square[] = [];
  for (let rank = 0; rank < 8; rank++) for (let file = 0; file < 8; file++) out.push({ file, rank });
  return out;
}

export function diffMoves(old: Board | null, next: Board): PieceMove[] {
  if (!old) return [];
  const at = (b: Board, s: Square) => b[s.rank][s.file];
  // Source: held a piece, now empty. Destination: holds a piece it did not hold before.
  const sources = squares().filter((s) => at(old, s) && !at(next, s));
  const dests = squares().filter((s) => at(next, s) && !samePiece(at(old, s), at(next, s)));

  const moves: PieceMove[] = [];
  const used = new Set<string>();
  for (const to of dests) {
    const piece = at(next, to)!;
    const from = sources.find((s) => !used.has(squareKey(s)) && samePiece(at(old, s), piece));
    if (!from) return []; // e.g. a promotion: nothing it came from
    used.add(squareKey(from));
    moves.push({ piece, from, to });
  }

  if (moves.length === 1) return moves;
  const castling =
    moves.length === 2 &&
    moves[0].piece.color === moves[1].piece.color &&
    moves.some((m) => m.piece.kind === "king") &&
    moves.some((m) => m.piece.kind === "rook");
  return castling ? moves : [];
}
