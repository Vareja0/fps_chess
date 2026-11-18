// Print a top-down ASCII map of an arena's collision (plan crypt-layout D8):
// one character per 1 m in x and 2 m in z, north (+z) at the top.
// `#` >= 2.85 m, `o` 2-2.85 m, `=` 1.2-2 m, `_` < 1.2 m, `P` platform
// (a 4 m box at most 1 m tall), `/` ramp, `S` spawn, space = open floor.
// Usage: node scripts/arena-map.mjs <arena.json>
import { readFileSync } from "node:fs";

const [file] = process.argv.slice(2);
if (!file) {
  console.error("usage: arena-map.mjs <arena.json>");
  process.exit(1);
}
const arena = JSON.parse(readFileSync(file, "utf8"));
/** The invisible bounds are the 30 m tall boxes; they are not drawn. */
const boxes = arena.boxes.filter((b) => b.max[1] < 30);
const ramps = arena.ramps ?? [];

function glyph(b) {
  const h = b.max[1];
  const platform = h <= 1 && b.max[0] - b.min[0] > 3.5 && b.max[2] - b.min[2] > 3.5;
  if (platform) return "P";
  if (h >= 2.85) return "#";
  if (h >= 2) return "o";
  if (h >= 1.2) return "=";
  return "_";
}
const inside = (b, x, z) => b.min[0] <= x && x <= b.max[0] && b.min[2] <= z && z <= b.max[2];

const rows = [];
for (let z = 28; z >= -28; z -= 2) {
  let line = "";
  for (let x = -20; x <= 20; x += 1) {
    // Sample the point and two half-metre offsets, so thin pieces still show. The sampling is one-sided, so a
    // point-symmetric layout prints slightly asymmetric (a piece and its mirror can land a column apart).
    const hit = (s) => s.find((b) => inside(b, x, z) || inside(b, x + 0.5, z) || inside(b, x, z + 0.5));
    let c = " ";
    const box = hit(boxes);
    if (box) c = glyph(box);
    else if (hit(ramps)) c = "/";
    if (x === 0 && Math.abs(z) === 20) c = "S";
    line += c;
  }
  rows.push(`${String(z).padStart(4)} ${line}`);
}
console.log(rows.join("\n"));
console.log("     # wall/full cover  o 2-2.85 m  = 1.2-2 m  _ low  P platform  / ramp  S spawn");
