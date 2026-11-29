// The shipped models exist and carry no textures (plans: cartoon-look D8, #25).
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { describe, expect, test } from "vitest";

/** The JSON chunk of a binary glTF file. */
function glbJson(path: string): Record<string, unknown> {
  const buf = readFileSync(path);
  const jsonLength = buf.readUInt32LE(12);
  return JSON.parse(buf.subarray(20, 20 + jsonLength).toString("utf8"));
}

const shipped = (name: string) => fileURLToPath(new URL(`../public/models/${name}`, import.meta.url));
/** The arena pool: the kit arenas that ship (plan render-performance D5). */
const POOL: string[] = JSON.parse(readFileSync(new URL("../assets-src/arenas/pool.json", import.meta.url), "utf8"));

describe("shipped models", () => {
  for (const name of ["chess-set.glb", "guns/pistol.glb", "guns/shotgun.glb", "guns/smg.glb", "guns/assault_rifle.glb", "guns/heavy.glb", "arenas/placeholder.glb", ...POOL.map((n) => `arenas/${n}.glb`)]) {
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

describe("the arena pool (plan render-performance D5)", () => {
  test("P1: exactly the pool's kit arenas ship, each with its collision boxes", () => {
    const kitArenas = readdirSync(shipped("arenas"))
      .filter((f) => f.endsWith(".glb") && f !== "placeholder.glb")
      .map((f) => f.replace(".glb", ""));
    expect(kitArenas.sort()).toEqual([...POOL].sort());
    for (const name of POOL) expect(existsSync(fileURLToPath(new URL(`../../shared/arenas/${name}.json`, import.meta.url))), name).toBe(true);
  });

  for (const name of POOL) {
    test(`P2: ${name} merges to at most 40 draw calls a pass, and carries no vertex colours to lose`, () => {
      const json = glbJson(shipped(`arenas/${name}.glb`)) as { meshes: { primitives: { material?: number; attributes: Record<string, number> }[] }[] };
      const prims = json.meshes.flatMap((m) => m.primitives);
      expect(new Set(prims.map((p) => p.material)).size).toBeLessThanOrEqual(40);
      expect(prims.some((p) => "COLOR_0" in p.attributes)).toBe(false);
    });
  }
});
