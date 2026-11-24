// The shipped models exist and carry no textures (plans: cartoon-look D8, #25).
import { existsSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { describe, expect, test } from "vitest";

/** The JSON chunk of a binary glTF file. */
function glbJson(path: string): Record<string, unknown> {
  const buf = readFileSync(path);
  const jsonLength = buf.readUInt32LE(12);
  return JSON.parse(buf.subarray(20, 20 + jsonLength).toString("utf8"));
}

const shipped = (name: string) => fileURLToPath(new URL(`../public/models/${name}`, import.meta.url));

describe("shipped models", () => {
  for (const name of ["chess-set.glb", "guns/pistol.glb", "guns/shotgun.glb", "guns/assault_rifle.glb", "guns/heavy.glb", "arenas/placeholder.glb", "arenas/crypt.glb", "arenas/courtyard.glb", "arenas/crucible.glb", "arenas/crossroads.glb", "arenas/monolith.glb", "arenas/split.glb"]) {
    test(`${name} exists, compressed, with no textures`, () => {
      expect(existsSync(shipped(name))).toBe(true);
      const json = glbJson(shipped(name));
      expect(json.images ?? []).toEqual([]);
      expect(json.textures ?? []).toEqual([]);
      expect(JSON.stringify(json.materials ?? [])).not.toMatch(/Texture"/);
      expect(json.extensionsUsed).toContain("EXT_meshopt_compression");
    });
  }
});
