// Print a top-down ASCII map of an arena's collision (plan crypt-layout D8):
// north (+z) at the top, over the room inside the invisible bounds. A large
// room prints one character per 1 m in x and 2 m in z; a room whose larger
// side is at most 20 m prints one per 0.5 m both ways (plan map-pool D9).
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

// The room: the inner faces of the invisible bounds.
const tall = arena.boxes.filter((b) => b.max[1] >= 30);
const room = {
  west: Math.min(...tall.map((b) => b.max[0])),
  east: Math.max(...tall.map((b) => b.min[0])),
  south: Math.min(...tall.map((b) => b.max[2])),
  north: Math.max(...tall.map((b) => b.min[2])),
};
const small = Math.max(room.east - room.west, room.north - room.south) <= 20;
const [dx, dz, off] = small ? [0.5, 0.5, 0.25] : [1, 2, 0.5];
const label = (z) => (small ? z.toFixed(1).padStart(5) : String(z).padStart(4));
const spawns = arena.spawns ?? [];

const rows = [];
for (let k = 0; room.north - k * dz >= room.south - 1e-6; k++) {
  const z = room.north - k * dz;
  let line = "";
  for (let c = 0; room.west + c * dx <= room.east + 1e-6; c++) {
    const x = room.west + c * dx;
    // Sample the point and offsets, so thin pieces still show. A large room samples one side only, so a
    // point-symmetric layout prints slightly asymmetric (a piece and its mirror can land a column apart).
    // A small room samples both sides, so the walls on all four edges show.
    const probes = small
      ? [[0, 0], [off, 0], [-off, 0], [0, off], [0, -off]]
      : [[0, 0], [off, 0], [0, off]];
    const hit = (s) => s.find((b) => probes.some(([px, pz]) => inside(b, x + px, z + pz)));
    let ch = " ";
    const box = hit(boxes);
    if (box) ch = glyph(box);
    else if (hit(ramps)) ch = "/";
    if (spawns.some((s) => Math.abs(s[0] - x) < dx / 2 && Math.abs(s[2] - z) < dz / 2)) ch = "S";
    line += ch;
  }
  rows.push(`${label(z)} ${line}`);
}
console.log(rows.join("\n"));
console.log("     # wall/full cover  o 2-2.85 m  = 1.2-2 m  _ low  P platform  / ramp  S spawn");
