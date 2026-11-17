// Captured pieces derived from the current board (plan: docs/plans/hud.md, D2). Pure.
// A promoted-then-captured piece reads as the pawn it came from — no board-only
// rule can distinguish that from a plain pawn capture (net material is equal).
import type { Board, Color, PieceKind } from "../net/protocol";

type CountedKind = Exclude<PieceKind, "king">;

/** The counting table: kings are excluded (a live position always has both). */
const INITIAL: Record<CountedKind, number> = { queen: 1, rook: 2, bishop: 2, knight: 2, pawn: 8 };

/** Emit order: piece value descending; bishop before knight within a value. */
const ORDER: CountedKind[] = ["queen", "rook", "bishop", "knight", "pawn"];

/** Pieces each side has captured: the opponent's non-king pieces missing from the board. */
export function capturedBy(board: Board): Record<Color, PieceKind[]> {
  const on: Record<Color, Record<CountedKind, number>> = {
    white: { queen: 0, rook: 0, bishop: 0, knight: 0, pawn: 0 },
    black: { queen: 0, rook: 0, bishop: 0, knight: 0, pawn: 0 },
  };
  for (const row of board) {
    for (const p of row) {
      if (p && p.kind !== "king") on[p.color][p.kind]++;
    }
  }
  const out: Record<Color, PieceKind[]> = { white: [], black: [] };
  for (const color of ["white", "black"] as Color[]) {
    // What `color` has captured = the opponent's pieces missing from the board.
    const enemy: Color = color === "white" ? "black" : "white";
    const onBoard = on[enemy];
    const counts = { queen: 0, rook: 0, bishop: 0, knight: 0, pawn: 0 } as Record<CountedKind, number>;
    let extraSum = 0;
    for (const k of ORDER) {
      const missing = Math.max(0, INITIAL[k] - onBoard[k]);
      extraSum += Math.max(0, onBoard[k] - INITIAL[k]);
      counts[k] = missing;
    }
    counts.pawn = Math.max(0, counts.pawn - Math.min(extraSum, counts.pawn));
    for (const k of ORDER) {
      for (let i = 0; i < counts[k]; i++) out[color].push(k);
    }
  }
  return out;
}
