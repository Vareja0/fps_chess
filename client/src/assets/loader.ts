// glTF loading. Models come from `VITE_ASSETS_URL` (a CDN in production)
// or `/models/` served by Vite from `client/public/models/` in dev.
// Models are compressed (`npm run optimize:models`): meshopt geometry and
// WebP textures. Meshopt nodes carry a dequantisation transform, so never
// overwrite a loaded node's position/scale; wrap it in a Group instead.
import { GLTFLoader, type GLTF } from "three/examples/jsm/loaders/GLTFLoader.js";
import { MeshoptDecoder } from "three/examples/jsm/libs/meshopt_decoder.module.js";

const BASE = ((import.meta.env.VITE_ASSETS_URL as string | undefined) ?? "/models").replace(/\/$/, "");
const loader = new GLTFLoader().setMeshoptDecoder(MeshoptDecoder);
const cache = new Map<string, Promise<GLTF>>();

/** Load (once) a glTF by path relative to the asset base, e.g. "pieces/knight.glb". */
export function loadModel(path: string): Promise<GLTF> {
  let p = cache.get(path);
  if (!p) {
    p = loader.loadAsync(`${BASE}/${path}`);
    cache.set(path, p);
  }
  return p;
}
