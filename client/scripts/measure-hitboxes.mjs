// Print each chess piece's silhouette as the duel shows it (scaled to the
// 1.8 m hitbox height): per 0.1 m band, the largest half-width along x/z
// (metres). The per-kind hitbox table in `shared/src/hitbox.rs` is tuned
// from this; rerun it after changing the chess set.
// Usage: node scripts/measure-hitboxes.mjs [public/models/chess-set.glb]
import { NodeIO, getBounds } from "@gltf-transform/core";
import { ALL_EXTENSIONS } from "@gltf-transform/extensions";
import { MeshoptDecoder } from "meshoptimizer";

const HEIGHT = 1.8;
const BANDS = 18;
await MeshoptDecoder.ready;
const io = new NodeIO().registerExtensions(ALL_EXTENSIONS).registerDependencies({ "meshopt.decoder": MeshoptDecoder });
const doc = await io.read(process.argv[2] ?? "public/models/chess-set.glb");
const apply = (m, p) => [0, 1, 2].map((i) => m[i] * p[0] + m[4 + i] * p[1] + m[8 + i] * p[2] + m[12 + i]);

const seen = new Set();
console.log(`half-width (m) per ${HEIGHT / BANDS} m band, feet first`);
for (const node of doc.getRoot().listNodes()) {
  const kind = /^piece_([a-z]+)_white/.exec(node.getName())?.[1];
  if (!kind || seen.has(kind)) continue;
  seen.add(kind);
  const { min, max } = getBounds(node);
  const [cx, cz, h] = [(min[0] + max[0]) / 2, (min[2] + max[2]) / 2, max[1] - min[1]];
  const scale = HEIGHT / h;
  const bands = new Array(BANDS).fill(0);
  node.traverse((n) => {
    const mesh = n.getMesh();
    if (!mesh) return;
    const world = n.getWorldMatrix();
    for (const prim of mesh.listPrimitives()) {
      const pos = prim.getAttribute("POSITION");
      const el = [];
      for (let i = 0; i < pos.getCount(); i++) {
        const [x, y, z] = apply(world, pos.getElement(i, el));
        const b = Math.min(BANDS - 1, Math.floor(((y - min[1]) / h) * BANDS));
        bands[b] = Math.max(bands[b], Math.abs(x - cx) * scale, Math.abs(z - cz) * scale);
      }
    }
  });
  console.log(kind.padEnd(7), bands.map((r) => r.toFixed(2)).join(" "));
}
