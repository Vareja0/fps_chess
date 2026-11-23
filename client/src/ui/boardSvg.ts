// Draws the **Board preview** (plan menu-redesign D8) from its pure geometry
// (`boardPreview.ts`). DOM only; checked by eye (M1).
import { boardPreview, PREVIEW_VIEWBOX, type PreviewPiece } from "./boardPreview";
import { cssHex, type BoardTheme } from "../render/theme";

const SVG = "http://www.w3.org/2000/svg";
/** An SVG element with attributes. */
function svgEl<K extends keyof SVGElementTagNameMap>(tag: K, attrs: Record<string, string | number>): SVGElementTagNameMap[K] {
  const el = document.createElementNS(SVG, tag);
  for (const [k, v] of Object.entries(attrs)) el.setAttribute(k, String(v));
  return el;
}

/** Outlines and shadows: fixed in every theme; mirrors `PALETTE.outline` (this module stays Three.js-free). */
const LINE = "#050408";

/**
 * The **Board preview** as SVG (plan menu-redesign D8): base, squares, pieces back to front, in the
 * **Board theme**'s squares, frame and piece colours (plan board-themes D7).
 */
export function boardSvg(flipped: boolean, theme: BoardTheme): SVGSVGElement {
  const { squares, pieces } = boardPreview(flipped);
  const svg = svgEl("svg", { viewBox: PREVIEW_VIEWBOX, role: "img", "aria-label": "Chess board preview" });
  const pts = (points: [number, number][]) => points.map(([x, y]) => `${x},${y}`).join(" ");
  svg.append(
    svgEl("ellipse", { cx: 370, cy: 466, rx: 278, ry: 40, fill: LINE, opacity: 0.5 }),
    svgEl("path", { d: "M74 287 370 439 666 287v25L370 464 74 312Z", fill: cssHex(theme.frame), stroke: cssHex(theme.ui.line), "stroke-opacity": 0.3 }),
  );
  for (const sq of squares) svg.append(svgEl("polygon", { points: pts(sq.points), fill: cssHex(sq.dark ? theme.darkSquare : theme.lightSquare), stroke: LINE, "stroke-width": 0.3 }));
  for (const p of pieces) svg.append(pieceSvg(p, cssHex(p.white ? theme.whitePiece : theme.blackPiece)));
  return svg;
}

/** One piece: a shadow, a base, a body and a head that tells the kind apart. */
function pieceSvg(p: PreviewPiece, fill: string): SVGGElement {
  const h = p.height;
  const g = svgEl("g", { transform: `translate(${p.x} ${p.y})` });
  g.append(svgEl("ellipse", { cx: 5, cy: 4, rx: 17, ry: 6, fill: LINE, opacity: 0.3 }));
  const body = svgEl("g", { fill, stroke: LINE, "stroke-width": 0.8, "stroke-linejoin": "round" });
  body.append(
    svgEl("path", { d: "M-13 -3Q-15 2 -12 4Q0 10 12 4Q15 2 13 -3Z" }),
    svgEl("ellipse", { cy: -3, rx: 13, ry: 5 }),
    svgEl("path", { d: `M-9 -6Q-3 ${-h * 0.5} -5 ${-h + 10}H5Q3 ${-h * 0.5} 9 -6Q0 -2 -9 -6Z` }),
    svgEl("ellipse", { cy: -h + 10, rx: p.kind === "pawn" ? 7 : 9, ry: 3 }),
  );
  const top = -h + 10;
  const head: Record<PreviewPiece["kind"], string> = {
    pawn: `M-7 ${top - 6}a7 8 0 1 0 14 0a7 8 0 1 0 -14 0Z`,
    rook: `M-9 ${top}V${top - 13}h4v4h3v-4h4v4h3v-4h4V${top}Z`,
    knight: `M-7 ${top}L-9 ${top - 12}L0 ${top - 14}L4 ${top - 22}L8 ${top - 18}L6 ${top - 8}L8 ${top}Z`,
    bishop: `M-7 ${top}Q-9 ${top - 12} 0 ${top - 20}Q9 ${top - 12} 7 ${top}Z`,
    queen: `M-8 ${top}L-10 ${top - 13}L-4 ${top - 7}L0 ${top - 17}L4 ${top - 7}L10 ${top - 13}L8 ${top}Z`,
    king: `M-7 ${top}L-9 ${top - 12}H9L7 ${top}Z M-1.5 ${top - 12}V${top - 22}H1.5V${top - 12}Z M-5 ${top - 19}H5V${top - 16}H-5Z`,
  };
  body.append(svgEl("path", { d: head[p.kind] }));
  g.append(body);
  return g;
}
