// The **Practice range**'s piece picker data (plan practice-range D13).
import type { PieceKind, WeaponKind } from "../net/protocol";

/** Each piece's weapon: mirrors `shared::weapons::weapon_for` by hand (CLAUDE.md Rules). */
export const PRACTICE_WEAPON: Readonly<Record<PieceKind, WeaponKind>> = {
  pawn: "pistol",
  knight: "shotgun",
  bishop: "smg",
  rook: "assault_rifle",
  queen: "heavy",
  king: "assault_rifle",
};

/** The pieces in picker order. */
export const PRACTICE_PIECES: readonly PieceKind[] = ["pawn", "knight", "bishop", "rook", "queen", "king"];
