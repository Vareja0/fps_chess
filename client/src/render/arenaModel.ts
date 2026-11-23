// Loading a duel arena's model over its box blockout (plan:
// docs/plans/arena-model.md, D9). Pure apart from the injected loader.
import type * as THREE from "three";
import { arenaModelPath, buildArenaModel } from "./meshes";
import type { BoardTheme } from "./theme";

/**
 * The toon-built model of arena `name`, or null to keep the blockout: no
 * model path for the name, the load or the build failed (warned once; not retried, the
 * loader caches the failure), or `isCurrent()` says the scene moved on to
 * another arena by the time it arrived.
 */
export async function loadArenaModel(
  name: string,
  theme: BoardTheme,
  load: (path: string) => Promise<{ scene: THREE.Object3D }>,
  isCurrent: () => boolean,
): Promise<THREE.Object3D | null> {
  const path = arenaModelPath(name);
  if (!path) return null;
  try {
    const gltf = await load(path);
    return isCurrent() ? buildArenaModel(gltf.scene, theme) : null;
  } catch (e) {
    console.warn(`arena model ${path} failed to load; keeping the blockout`, e);
    return null;
  }
}
