// The arena model fits its collision boxes (plan: docs/plans/arena-model.md,
// M1–M8): one solid node per box of the shared layout fixture, bounds equal
// to that box, detail in the right role materials, a floor slab at y = 0.
// Checked on the generated source and on the shipped (meshopt) model.
import { execFileSync } from "node:child_process";
import { mkdtempSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { getBounds, NodeIO, type Document, type Node } from "@gltf-transform/core";
import { ALL_EXTENSIONS } from "@gltf-transform/extensions";
import { MeshoptDecoder } from "meshoptimizer";
import { beforeAll, describe, expect, test } from "vitest";
import { isWallBox as isWall } from "../src/render/meshes";

const path = (rel: string) => fileURLToPath(new URL(rel, import.meta.url));
const FIXTURE = path("../../shared/arenas/placeholder.json");
const SOURCE = path("../assets-src/arena-placeholder.glb");
const SHIPPED = path("../public/models/arenas/placeholder.glb");
const GENERATOR = path("./build-arena.mjs");
const TOLERANCE = 0.02;

type Box = { min: [number, number, number]; max: [number, number, number] };
const boxes: Box[] = JSON.parse(readFileSync(FIXTURE, "utf8")).boxes;

async function read(file: string): Promise<Document> {
  await MeshoptDecoder.ready;
  const io = new NodeIO()
    .registerExtensions(ALL_EXTENSIONS)
    .registerDependencies({ "meshopt.decoder": MeshoptDecoder });
  return io.read(file);
}

/** The meshes under `node` (itself included). */
function meshNodes(node: Node): Node[] {
  const out: Node[] = [];
  node.traverse((n) => {
    if (n.getMesh()) out.push(n);
  });
  return out;
}

function materialNames(node: Node): Set<string> {
  const names = new Set<string>();
  for (const n of meshNodes(node)) {
    for (const p of n.getMesh()!.listPrimitives()) names.add(p.getMaterial()?.getName() ?? "");
  }
  return names;
}

function expectBounds(node: Node, box: Box) {
  const { min, max } = getBounds(node);
  for (let i = 0; i < 3; i++) {
    expect(Math.abs(min[i] - box.min[i]), `${node.getName()} min[${i}]`).toBeLessThanOrEqual(TOLERANCE);
    expect(Math.abs(max[i] - box.max[i]), `${node.getName()} max[${i}]`).toBeLessThanOrEqual(TOLERANCE);
  }
}

const solidName = (i: number) => `solid_${String(i).padStart(2, "0")}`;

for (const [label, file] of [
  ["source", SOURCE],
  ["shipped", SHIPPED],
] as const) {
  describe(`arena model fits the placeholder layout (${label})`, () => {
    let doc: Document;
    let roots: Node[];
    const root = (name: string) => roots.find((n) => n.getName() === name)!;
    beforeAll(async () => {
      doc = await read(file);
      roots = doc.getRoot().getDefaultScene()!.listChildren();
    });

    test("M1: a floor and exactly one solid per layout box at the scene root", () => {
      const expected = ["floor", ...boxes.map((_, i) => solidName(i))];
      expect(roots.map((n) => n.getName()).sort()).toEqual(expected.sort());
    });

    test("M2: each solid's bounds are its box within 2 cm", () => {
      boxes.forEach((box, i) => expectBounds(root(solidName(i)), box));
    });

    test("M3: the floor slab tops out at y = 0 and covers the room; seams barely above", () => {
      const slab = root("floor").listChildren().find((n) => n.getName() === "floor_slab")!;
      const { min, max } = getBounds(slab);
      expect(Math.abs(max[1])).toBeLessThanOrEqual(TOLERANCE);
      expect(min[0]).toBeLessThanOrEqual(-20);
      expect(max[0]).toBeGreaterThanOrEqual(20);
      expect(min[2]).toBeLessThanOrEqual(-28);
      expect(max[2]).toBeGreaterThanOrEqual(28);
      expect(getBounds(root("floor")).max[1]).toBeLessThanOrEqual(TOLERANCE);
    });

    test("M4: materials are exactly the five roles", () => {
      expect(doc.getRoot().listMaterials().map((m) => m.getName()).sort()).toEqual(
        ["cover", "floor", "seam", "trim", "wall"],
      );
    });

    test("M4: the floor slab is floor, the seams are seam, above it, across the room", () => {
      const child = (name: string) => root("floor").listChildren().find((n) => n.getName() === name)!;
      expect([...materialNames(child("floor_slab"))]).toEqual(["floor"]);
      expect([...materialNames(child("floor_seams"))]).toEqual(["seam"]);
      const seams = getBounds(child("floor_seams"));
      expect(seams.min[1]).toBeGreaterThan(0);
      expect([seams.min[0], seams.max[0], seams.min[2], seams.max[2]].map(Math.round)).toEqual([-20, 20, -28, 28]);
    });

    test("M6: walls are wall + trim, everything else cover + trim", () => {
      boxes.forEach((box, i) => {
        const names = materialNames(root(solidName(i)));
        expect([...names].sort(), solidName(i)).toEqual(isWall(box) ? ["trim", "wall"] : ["cover", "trim"]);
      });
    });

    test("M7: solids are detailed: ≥ 2 parts each, walls ≥ 5", () => {
      boxes.forEach((box, i) => {
        expect(meshNodes(root(solidName(i))).length, solidName(i)).toBeGreaterThanOrEqual(isWall(box) ? 5 : 2);
      });
    });
  });
}

test("M8: the committed source is exactly what the generator makes from the fixture", () => {
  const out = join(mkdtempSync(join(tmpdir(), "arena-")), "arena.glb");
  execFileSync("node", [GENERATOR, FIXTURE, out]);
  expect(readFileSync(out).equals(readFileSync(SOURCE))).toBe(true);
});

// ---- the kit arena (plan crypt-arena D3, D4) ----

// Every kit layout (plan arena-pool: crypt, courtyard, …).
const LAYOUTS = readdirSync(path("../assets-src/arenas"))
  .filter((f) => f.endsWith(".layout.json"))
  .map((f) => f.replace(".layout.json", ""));

test("every kit arena has a layout (plans arena-pool, map-pool)", () => {
  expect([...LAYOUTS].sort()).toEqual(["courtyard", "crossroads", "crucible", "crypt", "monolith", "split"]);
});

/** The shipped kit arenas: the pool (plan render-performance D5). */
const POOL: string[] = JSON.parse(readFileSync(path("../assets-src/arenas/pool.json"), "utf8"));

describe.each(POOL)("%s: the shipped model fits its generated boxes", (name) => {
  const layout = JSON.parse(readFileSync(path(`../assets-src/arenas/${name}.layout.json`), "utf8"));
  const generated = JSON.parse(readFileSync(path(`../../shared/arenas/${name}.json`), "utf8"));
  const arenaBoxes: Box[] = generated.boxes;
  const arenaRamps: Box[] = generated.ramps;
  /** Each placed piece's collision shape: the next box, or the next ramp for a ramp piece (plan ramps D9). */
  const shapes = (() => {
    let [b, r] = [0, 0];
    return layout.pieces.map((p: { ramp?: unknown }) => (p.ramp ? { ramp: arenaRamps[r++] } : { box: arenaBoxes[b++] }));
  })();
  let roots: Node[];
  const root = (name: string) => roots.find((n) => n.getName() === name)!;
  beforeAll(async () => {
    const doc = await read(path(`../public/models/arenas/${name}.glb`));
    roots = doc.getRoot().getDefaultScene()!.listChildren();
  });

  test("one box per placed piece (ramps aside), then the invisible bounds; one ramp per ramp piece", () => {
    const ramps = layout.pieces.filter((p: { ramp?: unknown }) => p.ramp).length;
    expect(arenaRamps).toHaveLength(ramps);
    expect(arenaBoxes).toHaveLength(layout.pieces.length - ramps + layout.bounds.length);
  });

  test("a floor and exactly one solid per placed piece at the scene root", () => {
    const expected = ["floor", ...layout.pieces.map((_: unknown, i: number) => solidName(i))];
    expect(roots.map((n) => n.getName()).sort()).toEqual(expected.sort());
  });

  test("each solid's bounds are its box within 2 cm; a ramp's footprint too (its high end may be trimmed up to 5 cm to meet its platform flush), its top within 10 cm (ramps D3)", () => {
    shapes.forEach((shape: { box?: Box; ramp?: Box }, i: number) => {
      const node = root(solidName(i));
      if (shape.box) return expectBounds(node, shape.box);
      const { min, max } = getBounds(node);
      const r = shape.ramp!;
      // The high end: compose trims it back to the platform's near face (plan tick-60).
      const ends: Record<string, [number, string]> = { pos_x: [0, "max"], neg_x: [0, "min"], pos_z: [2, "max"], neg_z: [2, "min"] };
      const high = ends[(r as Box & { rise: string }).rise];
      const tolerance = (a: number, end: "min" | "max") => (a === high[0] && end === high[1] ? 0.05 : TOLERANCE);
      for (const a of [0, 2]) {
        expect(Math.abs(min[a] - r.min[a])).toBeLessThanOrEqual(tolerance(a, "min"));
        expect(Math.abs(max[a] - r.max[a])).toBeLessThanOrEqual(tolerance(a, "max"));
      }
      expect(Math.abs(min[1] - r.min[1])).toBeLessThanOrEqual(TOLERANCE);
      expect(Math.abs(max[1] - r.max[1])).toBeLessThanOrEqual(0.1);
    });
  });

  test("the floor tops out at y = 0 and covers the layout's floor (plan map-pool M1)", () => {
    const { min, max } = getBounds(root("floor"));
    expect(Math.abs(max[1])).toBeLessThanOrEqual(TOLERANCE);
    const { from, to } = layout.floor;
    expect([min[0], max[0], min[2], max[2]].map(Math.round)).toEqual([from[0], to[0], from[1], to[1]]);
  });

  test("recomposing the layout reproduces the committed boxes", () => {
    const dir = mkdtempSync(join(tmpdir(), `${name}-`));
    execFileSync("node", [path("./compose-arena.mjs"), path(`../assets-src/arenas/${name}.layout.json`), join(dir, "a.glb"), join(dir, "boxes.json")]);
    expect(readFileSync(join(dir, "boxes.json"), "utf8")).toBe(readFileSync(path(`../../shared/arenas/${name}.json`), "utf8"));
  });
});

describe("compose: ramp placements become ramps (plan ramps D9)", () => {
  test("a layout without two spawns is refused (plan map-pool D5)", () => {
    const dir = mkdtempSync(join(tmpdir(), "nospawn-"));
    const file = join(dir, "n.layout.json");
    writeFileSync(file, JSON.stringify({ name: "n", floor: { piece: "Piso_Xadrez_4m", from: [-2, -2], to: [2, 2], tile: 4, top: 0 }, pieces: [], bounds: [] }));
    expect(() => execFileSync("node", [path("./compose-arena.mjs"), file, join(dir, "a.glb"), join(dir, "b.json")], { stdio: "pipe" })).toThrow(/spawns/);
  });

  test("a ramp's rise follows its rotation; its top is the layout's, its bottom the floor", () => {
    const dir = mkdtempSync(join(tmpdir(), "ramps-"));
    const layout = {
      name: "t",
      spawns: [[0, 0, -1], [0, 0, 1]],
      floor: { piece: "Piso_Xadrez_4m", from: [-2, -2], to: [2, 2], tile: 4, top: 0 },
      pieces: [0, 90, 180, 270].map((rot, i) => ({
        piece: "Rampa_Pedra_4m",
        pos: [i * 10, 0, 0],
        rot,
        ramp: { top: 0.9 },
      })),
      bounds: [],
    };
    writeFileSync(join(dir, "t.layout.json"), JSON.stringify(layout));
    execFileSync("node", [path("./compose-arena.mjs"), join(dir, "t.layout.json"), join(dir, "t.glb"), join(dir, "t.json")]);
    const out = JSON.parse(readFileSync(join(dir, "t.json"), "utf8"));
    expect(out.boxes).toEqual([]);
    expect(out.ramps.map((r: { rise: string }) => r.rise)).toEqual(["neg_z", "neg_x", "pos_z", "pos_x"]);
    for (const r of out.ramps) {
      expect(r.min[1]).toBe(0);
      expect(r.max[1]).toBe(0.9);
    }
    // Rotated a quarter turn, the 2 x 4 m ramp is 4 m along x.
    expect(out.ramps[1].max[0] - out.ramps[1].min[0]).toBeCloseTo(4, 1);
  });
});

describe("arena-map.mjs (plan crypt-layout D8)", () => {
  test("draws the crypt top-down: 29 rows, walls on the outer rows, both spawns", () => {
    const out = execFileSync("node", [path("./arena-map.mjs"), path("../../shared/arenas/crypt.json")], { encoding: "utf8" });
    const rows = out.split("\n").filter((l) => /^\s*-?\d+ /.test(l));
    expect(rows).toHaveLength(29);
    for (const row of [rows[0], rows[28]]) expect(row.slice(5)).toMatch(/^#{41}$/);
    expect(rows[4].slice(5)[20]).toBe("S"); // z = 20
    expect(rows[24].slice(5)[20]).toBe("S"); // z = -20
    const map = rows.join("\n");
    for (const glyph of ["P", "/", "#", "o", "_"]) expect(map).toContain(glyph); // platforms, ramps, fences, tall and low cover
  });

  test("draws the courtyard too: 29 rows, both spawns, platforms and ramps", () => {
    const out = execFileSync("node", [path("./arena-map.mjs"), path("../../shared/arenas/courtyard.json")], { encoding: "utf8" });
    const rows = out.split("\n").filter((l) => /^\s*-?\d+ /.test(l));
    expect(rows).toHaveLength(29);
    expect(rows[4].slice(5)[20]).toBe("S");
    expect(rows[24].slice(5)[20]).toBe("S");
    for (const glyph of ["P", "/"]) expect(rows.join("\n")).toContain(glyph);
  });

  test("draws crucible in 1 m cells: 37 × 37, walls on the outer rows, both spawns (plan map-pool M3)", () => {
    const out = execFileSync("node", [path("./arena-map.mjs"), path("../../shared/arenas/crucible.json")], { encoding: "utf8" });
    const cells = out
      .split("\n")
      .filter((l) => /^\s*-?\d/.test(l))
      .map((r) => r.slice(5));
    expect(cells).toHaveLength(37);
    for (const r of cells) expect(r).toHaveLength(37);
    for (const r of [cells[0], cells[36]]) expect(r).toMatch(/^#{37}$/);
    const { spawns } = JSON.parse(readFileSync(path("../../shared/arenas/crucible.json"), "utf8"));
    for (const [x, , z] of spawns) expect(cells[Math.round(18 - z)][Math.round(x + 18)]).toBe("S");
  });

  test("draws a room up to 40 m in 1 m cells, the spawns where the arena puts them (plan map-pool D9)", () => {
    const dir = mkdtempSync(join(tmpdir(), "small-"));
    const file = join(dir, "small.json");
    const bound = (min: number[], max: number[]) => ({ min, max });
    writeFileSync(
      file,
      JSON.stringify({
        name: "small",
        spawns: [[-13, 0, -13], [13, 0, 13]],
        boxes: [
          { min: [-1, 0, -1], max: [1, 3, 1] },
          bound([-19, 0, 18], [19, 30, 19]),
          bound([-19, 0, -19], [19, 30, -18]),
          bound([18, 0, -19], [19, 30, 19]),
          bound([-19, 0, -19], [-18, 30, 19]),
        ],
        ramps: [],
      }),
    );
    const out = execFileSync("node", [path("./arena-map.mjs"), file], { encoding: "utf8" });
    const rows = out.split("\n").filter((l) => /^\s*-?\d/.test(l));
    expect(rows).toHaveLength(37); // z 18 .. -18 every 1 m, both edges
    const cells = rows.map((r) => r.slice(5));
    for (const r of cells) expect(r).toHaveLength(37);
    // Row k is z = 18 - k, column c is x = -18 + c.
    expect(cells[31][5]).toBe("S"); // (-13, -13)
    expect(cells[5][31]).toBe("S"); // (13, 13)
    expect(cells[18][18]).toBe("#"); // the centre block
    expect(cells[18][10]).toBe(" ");
  });

});
