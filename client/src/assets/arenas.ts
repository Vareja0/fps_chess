// Duel arena models, loaded once and merged by material (plan
// render-performance D1, D2, D6), and prefetched in the background so a duel
// finds its arena ready.
import type * as THREE from "three";
import { arenaModelPath } from "../render/meshes";
import { mergeByMaterial } from "../render/arenaMerge";
import { cached } from "./cache";
import { fetchModel } from "./loader";

/**
 * Arena `name`'s model, loaded and merged once (a failure is retried next time). Downloaded
 * uncached: only the merged copy is kept, not the unmerged glTF as well.
 */
export const loadArena: (name: string) => Promise<THREE.Object3D> = cached(async (name: string) => {
  const path = arenaModelPath(name);
  if (!path) throw new Error(`no arena model for ${JSON.stringify(name)}`);
  return mergeByMaterial((await fetchModel(path)).scene);
});

/** The arena pool: the kit arenas that ship (plan render-performance D5; `shared::arena::pool()` is tested against it). */
export { default as ARENA_POOL } from "../../assets-src/arenas/pool.json";

/**
 * Load `names` one after another in the background, each waited for before
 * the next (no burst of downloads); a failure is warned and skipped, and
 * `load` retries it when the duel asks (plan render-performance D6).
 */
export async function prefetchArenas(names: readonly string[], load: (name: string) => Promise<unknown>): Promise<void> {
  for (const name of names) {
    try {
      await load(name);
    } catch (e) {
      console.warn(`prefetching arena ${name} failed; its duel will try again`, e);
    }
  }
}
