// The shipped model carries no textures (plan: docs/plans/cartoon-look.md, D8, T11).
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { expect, test } from "vitest";

/** The JSON chunk of a binary glTF file. */
function glbJson(path: string): Record<string, unknown> {
  const buf = readFileSync(path);
  const jsonLength = buf.readUInt32LE(12);
  return JSON.parse(buf.subarray(20, 20 + jsonLength).toString("utf8"));
}

test("the shipped chess set has no textures", () => {
  const json = glbJson(fileURLToPath(new URL("../public/models/chess-set.glb", import.meta.url)));
  expect(json.images ?? []).toEqual([]);
  expect(json.textures ?? []).toEqual([]);
  const materials = JSON.stringify(json.materials ?? []);
  expect(materials).not.toMatch(/Texture"/);
});
