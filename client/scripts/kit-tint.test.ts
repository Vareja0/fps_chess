// The kit arenas in every board theme (plan board-themes D15b, D17, W7): the
// shipped models' authored colours, tinted per theme, never make a duel body
// harder to see than Crypt (today's look) does, capped at ΔE 25.
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { NodeIO } from "@gltf-transform/core";
import { ALL_EXTENSIONS } from "@gltf-transform/extensions";
import { MeshoptDecoder } from "meshoptimizer";
import * as THREE from "three";
import { beforeAll, describe, expect, test } from "vitest";
import { deltaE } from "../src/render/palette";
import { kitColor, THEMES, themeById } from "../src/render/theme";

/** The shipped kit arenas: the pool (plan render-performance D5). */
const ARENAS: string[] = JSON.parse(readFileSync(new URL("../assets-src/arenas/pool.json", import.meta.url), "utf8"));
const kit = new Set<number>();

beforeAll(async () => {
  await MeshoptDecoder.ready;
  const io = new NodeIO().registerExtensions(ALL_EXTENSIONS).registerDependencies({ "meshopt.decoder": MeshoptDecoder });

test("P3: the pool's kit arenas still bring many authored colours (plan render-performance)", () => {
  expect(kit.size).toBeGreaterThan(10);
});
  for (const name of ARENAS) {
    const doc = await io.read(fileURLToPath(new URL(`../public/models/arenas/${name}.glb`, import.meta.url)));
    for (const m of doc.getRoot().listMaterials()) {
      if (m.getEmissiveFactor().some((v) => v > 0)) continue; // the glow stays as authored
      const [r, g, b] = m.getBaseColorFactor();
      // As three reads it: linear factors, shown as sRGB (`Color.getHex`).
      kit.add(new THREE.Color().setRGB(r, g, b, THREE.LinearSRGBColorSpace).getHex());
    }
  }
});

/** How far the nearer side's duel body is from `under`. */
const bodyDistance = (theme: (typeof THEMES)[number], under: number) =>
  Math.min(deltaE(theme.whitePiece, under), deltaE(theme.blackPiece, under));

describe("kit arenas in every theme (W7)", () => {
  test("the shipped arenas have kit colours to check", () => {
    expect(kit.size).toBeGreaterThan(10);
  });

  for (const theme of THEMES) {
    test(`${theme.name}: duel bodies read on the tinted kit at least as well as in Crypt`, () => {
      const crypt = themeById("crypt");
      for (const authored of kit) {
        const floor = Math.min(25, bodyDistance(crypt, authored));
        expect(bodyDistance(theme, kitColor(authored, theme)), authored.toString(16)).toBeGreaterThanOrEqual(floor - 1e-9);
      }
    });
  }
});
