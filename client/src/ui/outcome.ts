// The outcome panel after a duel (plan: docs/plans/duel-view.md, D5, D6). Pure.
import type { ChessMove, DuelEndReason, DuelRole, PieceKind, Square } from "../net/protocol";
import { squareName } from "../game/board";
import { duelEndedText } from "./text";

export interface DuelOutcome {
  winner: DuelRole;
  reason: DuelEndReason;
  attacker: PieceKind;
  defender: PieceKind;
  myRole: DuelRole;
}

export interface OutcomeLines {
  headline: string;
  /** What happened to the board, from my side; null without a square. */
  board: string | null;
}

export function outcomeText(o: DuelOutcome & { square: Square | null }): OutcomeLines {
  const headline = duelEndedText(o, o.myRole);
  if (!o.square) return { headline, board: null };
  const at = squareName(o.square);
  const attackerWon = o.winner === "attacker";
  const board =
    o.myRole === "attacker"
      ? attackerWon
        ? `Your ${o.attacker} took the ${o.defender} on ${at}.`
        : `Your ${o.attacker} was lost; their ${o.defender} holds ${at}.`
      : attackerWon
        ? `Your ${o.defender} on ${at} was taken by their ${o.attacker}.`
        : `Your ${o.defender} held ${at}; their ${o.attacker} was lost.`;
  return { headline, board };
}

/**
 * Holds a finished duel until the state that shows its board: the first
 * chess-phase state, if a clock runs there (no clock = the game is over and
 * game over replaces the panel). Used once, shown or not.
 */
export class OutcomeQueue {
  private pending: DuelOutcome | null = null;

  duelEnded(o: DuelOutcome): void {
    this.pending = o;
  }

  state(phase: "chess" | "duel", running: string | null, lastMove: ChessMove | null): OutcomeLines | null {
    if (phase !== "chess" || !this.pending) return null;
    const o = this.pending;
    this.pending = null;
    return running === null ? null : outcomeText({ ...o, square: lastMove?.to ?? null });
  }

  clear(): void {
    this.pending = null;
  }
}
