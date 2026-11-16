// Toon (cel) shading: flat light bands from a 3-step gradient map
// (plan: docs/plans/cartoon-look.md, D2, D10).
import * as THREE from "three";

let gradient: THREE.DataTexture | null = null;

/**
 * Shared 3-step gradient: shadow, mid, lit; nearest filtering keeps the
 * bands hard. The deep shadow step gives the dark look its drama (#32).
 */
export function gradientMap(): THREE.DataTexture {
  if (!gradient) {
    gradient = new THREE.DataTexture(new Uint8Array([40, 130, 255]), 3, 1, THREE.RedFormat);
    gradient.minFilter = THREE.NearestFilter;
    gradient.magFilter = THREE.NearestFilter;
    gradient.generateMipmaps = false;
    gradient.needsUpdate = true;
  }
  return gradient;
}

const materials = new Map<number, THREE.MeshToonMaterial>();

/** One toon material per colour, shared by every mesh of that colour. */
export function toonMaterial(color: number): THREE.MeshToonMaterial {
  let m = materials.get(color);
  if (!m) {
    m = new THREE.MeshToonMaterial({ color, gradientMap: gradientMap() });
    materials.set(color, m);
  }
  return m;
}

/** Give every mesh under `root` the toon material of `color` (textures dropped). */
export function toonify<T extends THREE.Object3D>(root: T, color: number): T {
  const material = toonMaterial(color);
  root.traverse((node) => {
    if (node instanceof THREE.Mesh) node.material = material;
  });
  return root;
}
