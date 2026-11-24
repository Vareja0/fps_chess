// The heads of the **Board preview**'s pieces (plan preview-knight D3): the
// part that tells the kinds apart, as SVG path data. Pure, so tested in node;
// `boardSvg.ts` draws them.
import type { PieceKind } from "../net/protocol";

/**
 * The SVG path `d` of `kind`'s head, its base on the collar at y = `top`,
 * centred on x = 0. A knight looks towards +x when `facing` is 1 and is
 * mirrored when -1; the other heads are symmetric.
 */
export function headPath(kind: PieceKind, top: number, facing: 1 | -1): string {
  void facing;
  switch (kind) {
    case "pawn":
      return `M-7 ${top - 6}a7 8 0 1 0 14 0a7 8 0 1 0 -14 0Z`;
    case "rook":
      return `M-9 ${top}V${top - 13}h4v4h3v-4h4v4h3v-4h4V${top}Z`;
    case "knight":
      return `M-7 ${top}L-9 ${top - 12}L0 ${top - 14}L4 ${top - 22}L8 ${top - 18}L6 ${top - 8}L8 ${top}Z`;
    case "bishop":
      return `M-7 ${top}Q-9 ${top - 12} 0 ${top - 20}Q9 ${top - 12} 7 ${top}Z`;
    case "queen":
      return `M-8 ${top}L-10 ${top - 13}L-4 ${top - 7}L0 ${top - 17}L4 ${top - 7}L10 ${top - 13}L8 ${top}Z`;
    case "king":
      return `M-7 ${top}L-9 ${top - 12}H9L7 ${top}Z M-1.5 ${top - 12}V${top - 22}H1.5V${top - 12}Z M-5 ${top - 19}H5V${top - 16}H-5Z`;
  }
}
