// Duel arena models, loaded once and merged by material (plan
// render-performance D1, D2, D6), and prefetched in the background so a duel
// finds its arena ready.
import type * as THREE from "three";
import { arenaModelPath } from "../render/meshes";
import { mergeByMaterial } from "../render/arenaMerge";
import { cached } from "./cache";
import { loadModel } from "./loader";

/** Arena `name`'s model, loaded and merged once (a failure is retried next time). */
export const loadArena: (name: string) => Promise<THREE.Object3D> = cached(async (name: string) => {
  const path = arenaModelPath(name);
  if (!path) throw new Error(`no arena model for ${JSON.stringify(name)}`);
  return mergeByMaterial((await loadModel(path)).scene);
});
