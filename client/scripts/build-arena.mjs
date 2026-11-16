// Generate an arena model (.glb) from a layout fixture (plan:
// docs/plans/arena-model.md, D1, D4–D6). One root node per collision box,
// `solid_NN` in fixture order, whose detail is only ever cut into the box
// (insets, chamfers), so its bounds are exactly the box; plus a `floor`.
// Usage: node scripts/build-arena.mjs <fixture.json> <out.glb>
//   (npm run build:arena writes assets-src/arena-placeholder.glb)
import { readFileSync } from "node:fs";
import { Document, NodeIO } from "@gltf-transform/core";

const [input, output] = process.argv.slice(2);
if (!input || !output) {
  console.error("usage: build-arena.mjs <fixture.json> <out.glb>");
  process.exit(1);
}
const { boxes } = JSON.parse(readFileSync(input, "utf8"));

const doc = new Document();
const buffer = doc.createBuffer();
const scene = doc.createScene("arena");
doc.getRoot().setDefaultScene(scene);

// Role materials (D7). Distinct base colours (the palette's, roughly) so
// `optimize`'s dedup can never merge two roles and lose a name; the client
// replaces them with toon materials by name anyway.
const ROLE_COLORS = { floor: 0x24212e, seam: 0x121018, wall: 0x2b2636, cover: 0x4b4560, trim: 0x3a3448 };
const materials = Object.fromEntries(
  Object.entries(ROLE_COLORS).map(([role, hex]) => [
    role,
    doc
      .createMaterial(role)
      .setBaseColorFactor([((hex >> 16) & 255) / 255, ((hex >> 8) & 255) / 255, (hex & 255) / 255, 1])
      .setMetallicFactor(0)
      .setRoughnessFactor(1),
  ]),
);

/**
 * Flat-shaded triangles of a vertical prism: a convex footprint polygon of
 * [x, z] points extruded from y0 to y1. Returns positions and normals.
 */
function prism(points, y0, y1) {
  const pos = [];
  const nrm = [];
  const n = points.length;
  const [cx, cz] = points.reduce(([a, b], [x, z]) => [a + x / n, b + z / n], [0, 0]);
  const tri = (a, b, c, normal) => {
    // Wind each triangle counter-clockwise seen from outside (glTF front face).
    const u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    const v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    const cross = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    const ordered = cross[0] * normal[0] + cross[1] * normal[1] + cross[2] * normal[2] >= 0 ? [a, b, c] : [a, c, b];
    for (const p of ordered) {
      pos.push(...p);
      nrm.push(...normal);
    }
  };
  for (let i = 1; i < n - 1; i++) {
    const [p0, p1, p2] = [points[0], points[i], points[i + 1]];
    tri([p0[0], y1, p0[1]], [p1[0], y1, p1[1]], [p2[0], y1, p2[1]], [0, 1, 0]);
    tri([p0[0], y0, p0[1]], [p1[0], y0, p1[1]], [p2[0], y0, p2[1]], [0, -1, 0]);
  }
  for (let i = 0; i < n; i++) {
    const [a, b] = [points[i], points[(i + 1) % n]];
    let [nx, nz] = [b[1] - a[1], -(b[0] - a[0])];
    const len = Math.hypot(nx, nz);
    [nx, nz] = [nx / len, nz / len];
    // Point the side's normal away from the footprint's centre.
    if (nx * ((a[0] + b[0]) / 2 - cx) + nz * ((a[1] + b[1]) / 2 - cz) < 0) [nx, nz] = [-nx, -nz];
    const normal = [nx, 0, nz];
    tri([a[0], y0, a[1]], [b[0], y0, b[1]], [b[0], y1, b[1]], normal);
    tri([a[0], y0, a[1]], [b[0], y1, b[1]], [a[0], y1, a[1]], normal);
  }
  return { pos, nrm };
}

/** Footprint of the x/z rectangle [x0, x1] × [z0, z1], corners cut by `c` (0 = square). */
function footprint(x0, x1, z0, z1, c = 0) {
  if (c <= 0) return [[x0, z0], [x1, z0], [x1, z1], [x0, z1]];
  return [
    [x0 + c, z0], [x1 - c, z0], [x1, z0 + c], [x1, z1 - c],
    [x1 - c, z1], [x0 + c, z1], [x0, z1 - c], [x0, z0 + c],
  ];
}

/** A mesh node named `name` from one or more prisms, in a role material. */
function part(name, role, ...prisms) {
  const pos = prisms.flatMap((p) => p.pos);
  const nrm = prisms.flatMap((p) => p.nrm);
  const primitive = doc
    .createPrimitive()
    .setAttribute("POSITION", doc.createAccessor().setType("VEC3").setArray(new Float32Array(pos)).setBuffer(buffer))
    .setAttribute("NORMAL", doc.createAccessor().setType("VEC3").setArray(new Float32Array(nrm)).setBuffer(buffer))
    .setMaterial(materials[role]);
  return doc.createNode(name).setMesh(doc.createMesh(name).addPrimitive(primitive));
}

/** Kind of cover from its box's size (D5; the wall test equals `buildArena`'s in meshes.ts). */
function kind(size) {
  if (size[0] > 40 || size[2] > 50) return "wall";
  if (size[1] >= 4) return "pillar";
  if (size[1] > 2) return "mid_wall";
  return "low_cover";
}

/** The parts of one solid: detail cut into the box, never out of it (D4, D5). */
function solidParts({ min, max }) {
  const size = [0, 1, 2].map((i) => max[i] - min[i]);
  const [x0, y0, z0] = min;
  const [x1, y1, z1] = max;
  const full = (c = 0) => footprint(x0, x1, z0, z1, c);
  const inset = (d, c = 0) => footprint(x0 + d, x1 - d, z0 + d, z1 - d, c);
  switch (kind(size)) {
    case "wall": {
      const alongX = size[0] > size[2];
      const [plinth, coping, recess] = [0.3, 0.25, 0.08];
      const panel = alongX ? footprint(x0, x1, z0 + recess, z1 - recess) : footprint(x0 + recess, x1 - recess, z0, z1);
      const parts = [
        part("plinth", "trim", prism(full(), y0, y0 + plinth)),
        part("panel", "wall", prism(panel, y0 + plinth, y1 - coping)),
        part("coping", "trim", prism(full(), y1 - coping, y1)),
      ];
      // Buttresses every 4 m from the wall's middle, full thickness, 0.4 m wide.
      const [lo, hi] = alongX ? [x0, x1] : [z0, z1];
      const mid = (lo + hi) / 2;
      let n = 0;
      for (let k = -Math.floor((hi - lo) / 8); k <= Math.floor((hi - lo) / 8); k++) {
        const c = mid + 4 * k;
        if (c - 0.2 < lo || c + 0.2 > hi) continue;
        const foot = alongX ? footprint(c - 0.2, c + 0.2, z0, z1) : footprint(x0, x1, c - 0.2, c + 0.2);
        parts.push(part(`buttress_${n++}`, "trim", prism(foot, y0 + plinth, y1 - coping)));
      }
      return parts;
    }
    case "pillar":
      return [
        part("base", "trim", prism(full(), y0, y0 + 0.3)),
        part("shaft", "cover", prism(inset(0.15, 0.1), y0 + 0.3, y1 - 0.3)),
        part("cap", "trim", prism(full(), y1 - 0.3, y1)),
      ];
    case "mid_wall":
      return [
        part("body", "cover", prism(full(0.08), y0, y1 - 0.15)),
        part("cap", "trim", prism(full(), y1 - 0.15, y1)),
      ];
    default:
      return [
        part("body", "cover", prism(full(0.12), y0, y1 - 0.1)),
        part("band", "trim", prism(full(), y1 - 0.1, y1)),
      ];
  }
}

// Floor (D6): a slab under the room and the walls, top at y = 0, and seams
// on a 4 m grid over the interior, just above it.
const floor = doc.createNode("floor");
floor.addChild(part("floor_slab", "floor", prism(footprint(-21, 21, -29, 29), -0.2, 0)));
const seams = [];
const [SEAM, SEAM_Y] = [0.02, 0.01]; // half-width, height above the slab
for (let x = -16; x <= 16; x += 4) seams.push(prism(footprint(x - SEAM, x + SEAM, -28, 28), SEAM_Y - 0.002, SEAM_Y));
for (let z = -24; z <= 24; z += 4) seams.push(prism(footprint(-20, 20, z - SEAM, z + SEAM), SEAM_Y - 0.002, SEAM_Y));
floor.addChild(part("floor_seams", "seam", ...seams));
scene.addChild(floor);

boxes.forEach((box, i) => {
  const solid = doc.createNode(`solid_${String(i).padStart(2, "0")}`);
  for (const p of solidParts(box)) solid.addChild(p);
  scene.addChild(solid);
});

await new NodeIO().write(output, doc);
console.log(`arena model: ${boxes.length} solids -> ${output}`);
