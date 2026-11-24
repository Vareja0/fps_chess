// The heads of the **Board preview**'s pieces (plan preview-knight D3): the
// part that tells the kinds apart, as SVG path data. Pure, so tested in node;
// `boardSvg.ts` draws them.
import type { PieceKind } from "../net/protocol";

/**
 * The knight's head looking right (plan preview-knight D1): commands with
 * their points, x across, y up from the collar (subtracted from `top`): neck
 * back, mane up to the ear, forehead down to the muzzle, chin notch, throat
 * back to the collar.
 */
const KNIGHT: readonly [string, ...[number, number][]][] = [
  ["M", [-8, 0]],
  ["L", [-8, 10]],
  ["Q", [-7, 20], [-2, 24]],
  ["L", [0, 28]],
  ["L", [2, 22]],
  ["Q", [7, 20], [10, 13]],
  ["L", [10, 10]],
  ["Q", [8, 8], [4, 10]],
  ["L", [1, 9]],
  ["Q", [3, 4], [6, 0]],
];

/** The knight's eye, looking right: `x` across, `dy` added to the collar's `top` (SVG y grows down, so negative is up), radius `r`. */
export const KNIGHT_EYE = { x: 2, dy: -18, r: 1.2 } as const;

/**
 * The SVG path `d` of `kind`'s head, its base on the collar at y = `top`,
 * centred on x = 0. A knight looks towards +x when `facing` is 1 and is
 * mirrored when -1; the other heads are symmetric.
 */
export function headPath(kind: PieceKind, top: number, facing: 1 | -1): string {
  switch (kind) {
    case "pawn":
      return `M-7 ${top - 6}a7 8 0 1 0 14 0a7 8 0 1 0 -14 0Z`;
    case "rook":
      return `M-9 ${top}V${top - 13}h4v4h3v-4h4v4h3v-4h4V${top}Z`;
    case "knight":
      return `${KNIGHT.map(([cmd, ...pts]) => cmd + pts.map(([x, up]) => `${x * facing} ${top - up}`).join(" ")).join(" ")} Z`;
    case "bishop":
      return `M-7 ${top}Q-9 ${top - 12} 0 ${top - 20}Q9 ${top - 12} 7 ${top}Z`;
    case "queen":
      return `M-8 ${top}L-10 ${top - 13}L-4 ${top - 7}L0 ${top - 17}L4 ${top - 7}L10 ${top - 13}L8 ${top}Z`;
    case "king":
      return `M-7 ${top}L-9 ${top - 12}H9L7 ${top}Z M-1.5 ${top - 12}V${top - 22}H1.5V${top - 12}Z M-5 ${top - 19}H5V${top - 16}H-5Z`;
  }
}
