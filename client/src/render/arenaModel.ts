// Loading a duel arena's model over its box blockout (plan:
// docs/plans/arena-model.md, D9). Pure apart from the injected loader.
import type * as THREE from "three";
import { arenaModelPath, buildArenaModel } from "./meshes";
import type { BoardTheme } from "./theme";

/**
 * The toon-built model of arena `name`, or null to keep the blockout: an
 * unsafe name (never loaded), the load or merge failed (warned; `load`
 * retries next time, plan render-performance D6), or `isCurrent()` says the
 * scene moved on to another arena by the time it arrived. `load` gives the
 * arena's loaded, merged model by name (`assets/arenas.ts` `loadArena`).
 */
export async function loadArenaModel(
  name: string,
  theme: BoardTheme,
  load: (name: string) => Promise<THREE.Object3D>,
  isCurrent: () => boolean,
): Promise<THREE.Object3D | null> {
  if (!arenaModelPath(name)) return null;
  try {
    const root = await load(name);
    return isCurrent() ? buildArenaModel(root, theme) : null;
  } catch (e) {
    console.warn(`arena model ${name} failed to load; keeping the blockout`, e);
    return null;
  }
}
