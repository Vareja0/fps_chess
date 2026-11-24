// The heads of the **Board preview**'s pieces (plan preview-knight D3): the
// part that tells the kinds apart, as SVG path data. Pure, so tested in node;
// `boardSvg.ts` draws them.
import type { PieceKind } from "../net/protocol";

/**
 * The knight looking right, traced from the side of the chess set's knight
 * (`client/public/models/chess-set.glb`, its long axis is the model's z):
 * its whole body above the base, neck, mane, ear, forehead, muzzle, the notch
 * under the jaw and the chest, for a piece 49 tall standing on y = 4.
 * Points (x across, y down), closed.
 */
const KNIGHT: readonly [number, number][] = [
  [-11.9, -4.9],
  [-9.5, -7.1],
  [-8.9, -8.7],
  [-11.9, -13.6],
  [-14.5, -21.1],
  [-14.6, -30.9],
  [-13.6, -34.7],
  [-10.4, -40.6],
  [-6.4, -44.9],
  [-2.0, -47.1],
  [2.0, -47.6],
  [4.3, -49.0],
  [5.2, -48.7],
  [5.1, -47.1],
  [6.3, -46.0],
  [6.8, -43.3],
  [9.8, -40.6],
  [16.6, -30.3],
  [17.2, -28.7],
  [17.1, -26.6],
  [15.3, -24.4],
  [6.1, -23.9],
  [10.3, -17.4],
  [11.9, -13.6],
  [11.9, -11.4],
  [9.4, -8.2],
  [10.0, -7.1],
  [12.6, -4.9],
];

/** The knight's eye, looking right: at (`x`, `y`) in the piece's frame (y down), radius `r`. */
export const KNIGHT_EYE = { x: 3, y: -38, r: 1.3 } as const;

/**
 * The SVG path `d` of `kind`'s head, its base on the collar at y = `top`,
 * centred on x = 0; the other heads are symmetric. A knight has no stem or
 * collar: its path is its whole body above the base (`top` unused), looking
 * towards +x when `facing` is 1, mirrored when -1.
 */
export function headPath(kind: PieceKind, top: number, facing: 1 | -1): string {
  switch (kind) {
    case "pawn":
      return `M-7 ${top - 6}a7 8 0 1 0 14 0a7 8 0 1 0 -14 0Z`;
    case "rook":
      return `M-9 ${top}V${top - 13}h4v4h3v-4h4v4h3v-4h4V${top}Z`;
    case "knight":
      return `M${KNIGHT.map(([x, y]) => `${x * facing} ${y}`).join(" L")} Z`;
    case "bishop":
      return `M-7 ${top}Q-9 ${top - 12} 0 ${top - 20}Q9 ${top - 12} 7 ${top}Z`;
    case "queen":
      return `M-8 ${top}L-10 ${top - 13}L-4 ${top - 7}L0 ${top - 17}L4 ${top - 7}L10 ${top - 13}L8 ${top}Z`;
    case "king":
      return `M-7 ${top}L-9 ${top - 12}H9L7 ${top}Z M-1.5 ${top - 12}V${top - 22}H1.5V${top - 12}Z M-5 ${top - 19}H5V${top - 16}H-5Z`;
  }
}
