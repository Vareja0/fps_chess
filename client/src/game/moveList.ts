// The **Move list** in the board view (plan move-list D6, D7, D11, D13):
// pure helpers turning the server's list into rows to show.
import type { DuelMark, GameResult, ListedMove } from "../net/protocol";

/** The language's letter for each English SAN piece letter. */
export type SanLetters = Record<"K" | "Q" | "R" | "B" | "N", string>;

export interface MoveCell {
  /** The move in the language's letters. */
  text: string;
  mark: DuelMark | null;
}

export interface MoveRow {
  number: number;
  white: MoveCell | null;
  black: MoveCell | null;
}

export interface MoveListView {
  rows: MoveRow[];
  /** Moves played. */
  count: number;
  /** `1-0`, `0-1`, `½-½` once the match is over. */
  score: string | null;
}

/** Swap SAN's piece letters, one character at a time: pt-BR maps K→R and R→T, so no chained replace. */
export function localizeSan(san: string, letters: SanLetters): string {
  let out = "";
  for (const c of san) out += c in letters ? letters[c as keyof SanLetters] : c;
  return out;
}

export function scoreText(result: GameResult): string {
  if (result.winner === "white") return "1-0";
  if (result.winner === "black") return "0-1";
  return "½-½";
}

export function moveListView(moves: ListedMove[], score: string | null, letters: SanLetters): MoveListView {
  const cell = (m: ListedMove | undefined): MoveCell | null => (m ? { text: localizeSan(m.san, letters), mark: m.duel } : null);
  const rows: MoveRow[] = [];
  for (let i = 0; i < moves.length; i += 2) rows.push({ number: i / 2 + 1, white: cell(moves[i]), black: cell(moves[i + 1]) });
  return { rows, count: moves.length, score };
}

/** Narrower than this, the list starts collapsed when nothing is stored. */
const NARROW_PX = 800;

/** A stored choice (`"1"` collapsed, `"0"` open) wins; else narrow windows start collapsed. */
export function startCollapsed(stored: string | null, width: number): boolean {
  if (stored === "1") return true;
  if (stored === "0") return false;
  return width < NARROW_PX;
}
