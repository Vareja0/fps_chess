// The generated hitbox table (plan tighter-hitboxes): measured from the
// shipped chess set, merged into segments, written to shared/hitboxes.json
// and its client copy.
import { fileURLToPath } from "node:url";
import { NodeIO } from "@gltf-transform/core";
import { ALL_EXTENSIONS } from "@gltf-transform/extensions";
import { MeshoptDecoder } from "meshoptimizer";
import { beforeAll, describe, expect, test } from "vitest";
import { readFileSync } from "node:fs";
import { hitboxJson, hitboxTable, measureBands, mergeBands } from "./hitboxes.mjs";

const KINDS = ["pawn", "knight", "bishop", "rook", "queen", "king"];
type Band = { rx: number; rz: number; minX: number; maxX: number; minZ: number; maxZ: number };
let white: Record<string, Band[]>;
let black: Record<string, Band[]>;

beforeAll(async () => {
  await MeshoptDecoder.ready;
  const io = new NodeIO().registerExtensions(ALL_EXTENSIONS).registerDependencies({ "meshopt.decoder": MeshoptDecoder });
  const doc = await io.read(fileURLToPath(new URL("../public/models/chess-set.glb", import.meta.url)));
  white = measureBands(doc, "white");
  black = measureBands(doc, "black");
});

describe("measureBands", () => {
  test("M1: every piece has 18 bands, none empty, none wider than 0.65 m", () => {
    expect(Object.keys(white).sort()).toEqual([...KINDS].sort());
    for (const kind of KINDS) {
      expect(white[kind]).toHaveLength(18);
      for (const b of white[kind]) {
        expect(b.rx, kind).toBeGreaterThan(0);
        expect(b.rz, kind).toBeGreaterThan(0);
        expect(Math.max(b.rx, b.rz), kind).toBeLessThanOrEqual(0.65);
      }
    }
  });

  test("M2: the knight is long front to back; the turned pieces are round", () => {
    const head = white.knight.slice(8, 14);
    const widest = head.reduce((a, b) => (b.rz > a.rz ? b : a));
    expect(widest.rz).toBeGreaterThanOrEqual(1.5 * widest.rx);
    for (const kind of ["pawn", "bishop", "rook", "queen"]) {
      for (const b of white[kind]) expect(Math.abs(b.rx - b.rz), kind).toBeLessThanOrEqual(0.02);
    }
  });

  test("M6: the pawn is centred on the axis", () => {
    for (const b of white.pawn) {
      expect(Math.abs(b.maxX + b.minX) / 2).toBeLessThanOrEqual(0.02);
      expect(Math.abs(b.maxZ + b.minZ) / 2).toBeLessThanOrEqual(0.02);
    }
  });

  test("M5: the black pieces match the white ones within 0.03 m", () => {
    for (const kind of KINDS) {
      black[kind].forEach((b, k) => {
        expect(Math.abs(b.rx - white[kind][k].rx), `${kind} band ${k}`).toBeLessThanOrEqual(0.03);
        expect(Math.abs(b.rz - white[kind][k].rz), `${kind} band ${k}`).toBeLessThanOrEqual(0.03);
      });
    }
  });
});

const band = (rx: number, rz = rx) => ({ rx, rz });

describe("mergeBands", () => {
  test("M3: neighbours within 0.02 m merge, taking the larger radii", () => {
    const segs = mergeBands([band(0.5, 0.5), band(0.51, 0.49), band(0.3), band(0.31), band(0.1, 0.4)]);
    expect(segs).toEqual([
      { bottom: 0, top: 0.2, rx: 0.51, rz: 0.5 },
      { bottom: 0.2, top: 0.4, rx: 0.31, rz: 0.31 },
      { bottom: 0.4, top: 0.5, rx: 0.1, rz: 0.4 },
    ]);
  });

  test("M3b: slow drift cannot chain past a 0.02 m spread", () => {
    const segs = mergeBands([band(0.5), band(0.51), band(0.52), band(0.53), band(0.54)]);
    expect(segs).toEqual([
      { bottom: 0, top: 0.3, rx: 0.52, rz: 0.52 },
      { bottom: 0.3, top: 0.5, rx: 0.54, rz: 0.54 },
    ]);
  });
});

describe("the hitbox table", () => {
  test("M5b: one hitbox fits both colours: the larger radius per band", () => {
    const flat = (r: number) => Array.from({ length: 18 }, () => band(r));
    const w = Object.fromEntries(KINDS.map((k) => [k, flat(0.3)]));
    const b = Object.fromEntries(KINDS.map((k) => [k, flat(0.2)]));
    b.knight = [band(0.2, 0.5), ...flat(0.2).slice(1)];
    const table = hitboxTable(w, b);
    expect(Object.keys(table)).toEqual(KINDS);
    expect(table.pawn).toEqual([{ bottom: 0, top: 1.8, rx: 0.3, rz: 0.3 }]);
    expect(table.knight[0]).toEqual({ bottom: 0, top: 0.1, rx: 0.3, rz: 0.5 });
  });

  test("M4: the shipped tables are current and identical", () => {
    const shared = readFileSync(new URL("../../shared/hitboxes.json", import.meta.url), "utf8");
    const client = readFileSync(new URL("../src/game/hitboxes.json", import.meta.url), "utf8");
    expect(client).toBe(shared);
    expect(shared).toBe(hitboxJson(hitboxTable(white, black)));
  });
});

describe("measureBands on a synthetic piece", () => {
  test("a triangle spanning every band is measured in each, not only where its corners are", async () => {
    const { Document } = await import("@gltf-transform/core");
    const doc = new Document();
    const buffer = doc.createBuffer();
    // A right triangle 1.8 m tall, 0.5 m wide at its feet, narrowing to 0 at
    // the top; corners only at the feet and the top. The node sits on the
    // model-board square at the origin, whose centre is 0.0289 m in.
    const c = 0.0578880906 / 2;
    const pos = doc
      .createAccessor()
      .setType("VEC3")
      .setArray(new Float32Array([c, 0, c, c + 0.5, 0, c, c, 1.8, c]))
      .setBuffer(buffer);
    const mesh = doc.createMesh().addPrimitive(doc.createPrimitive().setAttribute("POSITION", pos));
    doc.createScene().addChild(doc.createNode("piece_pawn_white").setMesh(mesh));
    const bands = measureBands(doc, "white").pawn;
    expect(bands).toHaveLength(18);
    // Half-width at a band's bottom y: 0.5 (1 - y / 1.8), rounded up.
    bands.forEach((b: Band, k: number) => {
      expect(b.rx, `band ${k}`).toBeCloseTo(Math.ceil(50 * (1 - k / 18) - 1e-6) / 100, 6);
    });
  });
});
