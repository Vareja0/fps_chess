// Compose an arena model (.glb) from kit pieces and write its collision boxes
// (plan: docs/plans/crypt-arena.md, D1-D4). The layout file places pieces
// from client/assets-src/<piece>.glb at a position with a Y rotation (a
// multiple of 90°). Each placement becomes a root node `solid_NN` (layout
// order) sharing its piece's meshes, and one axis-aligned box from the
// piece's bounds (or, with `ramp: { top }`, one ramp: plan ramps D9); `bounds` add invisible boxes; floor tiles are baked into
// one `floor` node (top at `floor.top`), visual only. The layout's `spawns`
// ([White's, Black's] feet, plan map-pool D5) are copied into the boxes file.
// Usage: node scripts/compose-arena.mjs <layout.json> <out.glb> <boxes.json>
import { readFileSync, writeFileSync } from "node:fs";
import { Document, NodeIO, getBounds } from "@gltf-transform/core";
import { ALL_EXTENSIONS } from "@gltf-transform/extensions";
import { mergeDocuments, prune, unpartition } from "@gltf-transform/functions";

const [layoutPath, outGlb, outBoxes] = process.argv.slice(2);
if (!layoutPath || !outGlb || !outBoxes) {
  console.error("usage: compose-arena.mjs <layout.json> <out.glb> <boxes.json>");
  process.exit(1);
}
const layout = JSON.parse(readFileSync(layoutPath, "utf8"));
if (!Array.isArray(layout.spawns) || layout.spawns.length !== 2) throw new Error(`${layoutPath}: "spawns" must list two feet positions (plan map-pool D5)`);
const io = new NodeIO().registerExtensions(ALL_EXTENSIONS);
const doc = new Document();
doc.createBuffer();

/** 4x4 column-major matrices (glTF layout). */
const mul = (a, b) => {
  const o = new Array(16).fill(0);
  for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) for (let k = 0; k < 4; k++) o[c * 4 + r] += a[k * 4 + r] * b[c * 4 + k];
  return o;
};
const point = (m, p) => [0, 1, 2].map((i) => m[i] * p[0] + m[4 + i] * p[1] + m[8 + i] * p[2] + m[12 + i]);
const dir = (m, v) => {
  const d = [0, 1, 2].map((i) => m[i] * v[0] + m[4 + i] * v[1] + m[8 + i] * v[2]);
  const l = Math.hypot(...d) || 1;
  return d.map((x) => x / l);
};
/** Rotation by `deg` (a multiple of 90) around +Y, then a translation. */
function placement(pos, deg) {
  if (deg % 90 !== 0) throw new Error(`rotation ${deg} is not a multiple of 90`);
  const t = (deg * Math.PI) / 180;
  const [c, s] = [Math.round(Math.cos(t)), Math.round(Math.sin(t))];
  return [c, 0, -s, 0, 0, 1, 0, 0, s, 0, c, 0, pos[0], pos[1], pos[2], 1];
}
const round = (v) => Math.round(v * 1e4) / 1e4;

/** Each kit piece merged once: its mesh nodes (mesh + matrix relative to the piece) and local bounds. */
const pieces = new Map();
async function piece(name) {
  if (pieces.has(name)) return pieces.get(name);
  const src = await io.read(new URL(`../assets-src/${name}.glb`, import.meta.url).pathname);
  const scene = src.getRoot().getDefaultScene() ?? src.getRoot().listScenes()[0];
  const bounds = getBounds(scene);
  const local = [];
  scene.traverse((n) => {
    if (n.getMesh()) local.push({ mesh: n.getMesh(), matrix: n.getWorldMatrix() });
  });
  const map = mergeDocuments(doc, src);
  const entry = { bounds, parts: local.map((p) => ({ mesh: map.get(p.mesh), matrix: [...p.matrix] })) };
  pieces.set(name, entry);
  return entry;
}

const scene = doc.createScene(layout.name);
doc.getRoot().setDefaultScene(scene);

// Floor: tiles baked into one mesh per material (one draw call each), top at `top`.
{
  const f = layout.floor;
  const kit = await piece(f.piece);
  const height = kit.bounds.max[1] - kit.bounds.min[1];
  const groups = new Map(); // material -> { pos, nrm, idx }
  for (let x = f.from[0] + f.tile / 2; x < f.to[0]; x += f.tile) {
    for (let z = f.from[1] + f.tile / 2; z < f.to[1]; z += f.tile) {
      const at = placement([x, f.top - height - kit.bounds.min[1], z], 0);
      for (const part of kit.parts) {
        const m = mul(at, part.matrix);
        for (const prim of part.mesh.listPrimitives()) {
          const mat = prim.getMaterial();
          if (!groups.has(mat)) groups.set(mat, { pos: [], nrm: [], idx: [] });
          const g = groups.get(mat);
          const base = g.pos.length / 3;
          const P = prim.getAttribute("POSITION");
          const N = prim.getAttribute("NORMAL");
          const el = [];
          for (let i = 0; i < P.getCount(); i++) {
            g.pos.push(...point(m, P.getElement(i, el)));
            g.nrm.push(...dir(m, N.getElement(i, el)));
          }
          const I = prim.getIndices();
          const count = I ? I.getCount() : P.getCount();
          for (let i = 0; i < count; i++) g.idx.push(base + (I ? I.getScalar(i) : i));
        }
      }
    }
  }
  const mesh = doc.createMesh("floor");
  const buffer = doc.getRoot().listBuffers()[0];
  for (const [mat, g] of groups) {
    mesh.addPrimitive(
      doc
        .createPrimitive()
        .setAttribute("POSITION", doc.createAccessor().setType("VEC3").setArray(new Float32Array(g.pos)).setBuffer(buffer))
        .setAttribute("NORMAL", doc.createAccessor().setType("VEC3").setArray(new Float32Array(g.nrm)).setBuffer(buffer))
        .setIndices(doc.createAccessor().setType("SCALAR").setArray(new Uint32Array(g.idx)).setBuffer(buffer))
        .setMaterial(mat),
    );
  }
  scene.addChild(doc.createNode("floor").setMesh(mesh));
}

// Solids: one root node per placement, sharing its piece's meshes, and its box.
const boxes = [];
const ramps = [];
/** A ramp piece rises toward -z in its own frame; its rise after a placement's rotation (plan ramps D9). */
function rise(at) {
  // at[8], at[10]: the x and z of the matrix's third column (where local +z goes); negated = the rotated -z.
  const [x, z] = [-at[8], -at[10]];
  if (x > 0.5) return "pos_x";
  if (x < -0.5) return "neg_x";
  return z > 0.5 ? "pos_z" : "neg_z";
}
for (const [i, p] of layout.pieces.entries()) {
  const kit = await piece(p.piece);
  const at = placement(p.pos, p.rot);
  const solid = doc.createNode(`solid_${String(i).padStart(2, "0")}`).setMatrix(at);
  for (const part of kit.parts) solid.addChild(doc.createNode(p.piece).setMatrix(part.matrix).setMesh(part.mesh));
  scene.addChild(solid);
  const { min, max } = kit.bounds;
  const corners = [];
  for (const x of [min[0], max[0]]) for (const y of [min[1], max[1]]) for (const z of [min[2], max[2]]) corners.push(point(at, [x, y, z]));
  const box = {
    min: [0, 1, 2].map((a) => round(Math.min(...corners.map((c) => c[a])))),
    max: [0, 1, 2].map((a) => round(Math.max(...corners.map((c) => c[a])))),
  };
  if (p.ramp) {
    // A ramp (plan ramps D3, D9): from the floor up to the height it leads to, not a box.
    ramps.push({ min: [box.min[0], 0, box.min[2]], max: [box.max[0], p.ramp.top, box.max[2]], rise: rise(at) });
  } else {
    boxes.push(box);
  }
}
for (const b of layout.bounds) boxes.push({ min: b.min.map(round), max: b.max.map(round) });

// A ramp's high end meets the platform it leads to flush (plan tick-60): the kit's ramp mesh reaches a few cm into
// the platform, which leaves the ramp's surface just under the platform's top where the body meets it, a lip it cannot
// step over. Trim that high end back to the platform's near face (a ramp leads onto one platform; any level box
// overlapping its high end is that platform).
for (const r of ramps) {
  const [axis, up] = { pos_x: [0, true], neg_x: [0, false], pos_z: [2, true], neg_z: [2, false] }[r.rise];
  const side = 2 - axis;
  for (const b of boxes) {
    const level = Math.abs(b.max[1] - r.max[1]) < 0.01;
    const alongside = b.min[side] < r.max[side] && b.max[side] > r.min[side];
    if (!level || !alongside) continue;
    if (up && b.min[axis] < r.max[axis] && b.max[axis] > r.max[axis]) r.max[axis] = b.min[axis];
    if (!up && b.max[axis] > r.min[axis] && b.min[axis] < r.min[axis]) r.min[axis] = b.max[axis];
  }
}

// The merged pieces' own scenes and nodes are not used; drop them.
for (const s of doc.getRoot().listScenes()) if (s !== scene) s.dispose();
await doc.transform(prune(), unpartition());
await io.write(outGlb, doc);
writeFileSync(outBoxes, JSON.stringify({ name: layout.name, spawns: layout.spawns, boxes, ramps }, null, 2) + "\n");
console.log(`arena ${layout.name}: ${layout.pieces.length} solids, ${boxes.length} boxes, ${ramps.length} ramps -> ${outGlb}, ${outBoxes}`);
