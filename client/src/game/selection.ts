// Board-view click logic (plan D3, D5, D14, D15). Pure: no DOM, no three.js.
import type { Board, ChessMove, Color, PhaseView, PieceKind, Square } from "../net/protocol";
import { promotionOptions } from "./promotion";

export interface Ctx {
  mySide: Color;
  myTurn: boolean;
  /** A proposed move awaits the server's answer. */
  pending: boolean;
  board: Board;
  legalMoves: ChessMove[];
}

export type Selection = { from: Square } | null;

export interface PromotionChoice {
  from: Square;
  to: Square;
  options: PieceKind[];
}

export interface ClickResult {
  sel: Selection;
  propose?: ChessMove;
  promotion?: PromotionChoice;
}

const same = (a: Square, b: Square) => a.file === b.file && a.rank === b.rank;

/** Legal destinations of the selected piece. */
export function targets(sel: Selection, legalMoves: ChessMove[]): Square[] {
  if (!sel) return [];
  const out: Square[] = [];
  for (const m of legalMoves) {
    if (same(m.from, sel.from) && !out.some((s) => same(s, m.to))) out.push(m.to);
  }
  return out;
}

/** What clicking `square` (null = off the board) does. */
export function click(sel: Selection, square: Square | null, ctx: Ctx): ClickResult {
  if (!ctx.myTurn || ctx.pending || !square) return { sel: null };

  if (sel && targets(sel, ctx.legalMoves).some((t) => same(t, square))) {
    const options = promotionOptions(ctx.legalMoves, sel.from, square);
    if (options.length > 0) return { sel, promotion: { from: sel.from, to: square, options } };
    const move = ctx.legalMoves.find((m) => same(m.from, sel.from) && same(m.to, square))!;
    return { sel: null, propose: move };
  }

  const piece = ctx.board[square.rank]?.[square.file];
  const mine = piece?.color === ctx.mySide;
  if (mine && targets({ from: square }, ctx.legalMoves).length > 0) return { sel: { from: square } };
  return { sel: null };
}

export function escape(_sel: Selection): Selection {
  return null;
}

export function choosePromotion(choice: PromotionChoice, kind: PieceKind): ChessMove {
  return { from: choice.from, to: choice.to, promotion: kind };
}

/** The parts of a match state that invalidate a selection (D15). */
export interface StateKey {
  board: Board;
  side_to_move: Color;
  phase: PhaseView;
  last_move: ChessMove | null;
}

/** Did the board, turn, phase or last move change? (A draw offer alone does not.) */
export function stateChanged(prev: StateKey | null, next: StateKey): boolean {
  if (!prev) return true;
  return (
    prev.side_to_move !== next.side_to_move ||
    prev.phase.type !== next.phase.type ||
    JSON.stringify(prev.last_move) !== JSON.stringify(next.last_move) ||
    JSON.stringify(prev.board) !== JSON.stringify(next.board)
  );
}
