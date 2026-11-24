// Measure each chess piece's silhouette as the duel shows it (plan
// tighter-hitboxes) and write the hitbox table: `shared/hitboxes.json` (the
// server's) and its byte-identical copy `client/src/game/hitboxes.json` (the
// debug view's). Rerun it after changing the chess set.
// Usage: node scripts/measure-hitboxes.mjs [--check] [public/models/chess-set.glb]
//   --check: write nothing; exit 1 when either file is out of date.
import { readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { NodeIO } from "@gltf-transform/core";
import { ALL_EXTENSIONS } from "@gltf-transform/extensions";
import { MeshoptDecoder } from "meshoptimizer";
import { HEIGHT, BANDS, hitboxTable, hitboxJson, measureBands } from "./hitboxes.mjs";

const args = process.argv.slice(2);
const check = args.includes("--check");
const glb = args.find((a) => a !== "--check") ?? fileURLToPath(new URL("../public/models/chess-set.glb", import.meta.url));
const OUTPUTS = ["../../shared/hitboxes.json", "../src/game/hitboxes.json"].map((p) => fileURLToPath(new URL(p, import.meta.url)));

await MeshoptDecoder.ready;
const io = new NodeIO().registerExtensions(ALL_EXTENSIONS).registerDependencies({ "meshopt.decoder": MeshoptDecoder });
const doc = await io.read(glb);

const white = measureBands(doc, "white");
const black = measureBands(doc, "black");
console.log(`half-widths rx/rz (m) per ${HEIGHT / BANDS} m band, feet first`);
for (const kind of Object.keys(white)) {
  console.log(kind.padEnd(7), "white", white[kind].map((b) => `${b.rx.toFixed(2)}/${b.rz.toFixed(2)}`).join(" "));
  console.log("".padEnd(7), "black", black[kind].map((b) => `${b.rx.toFixed(2)}/${b.rz.toFixed(2)}`).join(" "));
}

const json = hitboxJson(hitboxTable(white, black));
let stale = false;
for (const path of OUTPUTS) {
  let current = null;
  try {
    current = readFileSync(path, "utf8");
  } catch {
    // missing: stale
  }
  if (current === json) continue;
  stale = true;
  if (!check) writeFileSync(path, json);
  console.log(check ? `out of date: ${path}` : `wrote ${path}`);
}
if (check && stale) process.exit(1);
