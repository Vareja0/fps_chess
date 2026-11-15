// Player-facing text and button states. Pure: no DOM, no three.js.
import type { Color, GameResult, RejectReason, ResultReason } from "../net/protocol";

const REASON_TEXT: Record<ResultReason, string> = {
  checkmate: "checkmate",
  king_capture: "king captured",
  king_lost_duel: "king lost its duel",
  stalemate: "stalemate",
  threefold_repetition: "threefold repetition",
  fifty_move_rule: "fifty-move rule",
  bare_kings: "only kings left",
  opponent_left: "opponent left",
  resignation: "resignation",
  timeout: "time",
  draw_agreement: "agreement",
};

/** "You win — checkmate" / "You lose — time" / "Draw — stalemate". */
export function resultText(result: GameResult, mySide: Color | undefined): string {
  const why = REASON_TEXT[result.reason];
  if (result.winner === null) return `Draw — ${why}`;
  return result.winner === mySide ? `You win — ${why}` : `You lose — ${why}`;
}

const REJECT_TEXT: Record<RejectReason, string> = {
  illegal: "Illegal move",
  not_your_turn: "Not your turn",
  wrong_phase: "Wait for the duel to end",
};

export function rejectText(reason: RejectReason): string {
  return REJECT_TEXT[reason];
}

export type DrawButtons = "hidden" | "offer" | "pending" | "answer";

/** Which draw buttons to show (plan D11). */
export function drawButtons(input: {
  inMatch: boolean;
  phase: "chess" | "duel";
  drawOffer: Color | null;
  mySide: Color;
}): DrawButtons {
  if (!input.inMatch || input.phase !== "chess") return "hidden";
  if (input.drawOffer === null) return "offer";
  return input.drawOffer === input.mySide ? "pending" : "answer";
}
