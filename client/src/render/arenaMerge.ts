// An arena model merged into one mesh per material (plan render-performance
// D1): a kit arena places ~200 copies of a few pieces, ~600 draw calls, and
// the toon outline draws everything twice. Merging bakes each mesh's world
// transform into its vertices once, after loading; the look is unchanged
// because each merged mesh keeps its source material. Pure (no WebGL).
import * as THREE from "three";

interface Group {
  material: THREE.Material;
  positions: number[];
  normals: number[];
  indices: number[];
}

/**
 * `root`'s meshes merged by material: a Group of one Mesh per distinct source
 * material (first-seen order, named after it), with world-space Float32
 * positions and normals and Uint32 indices. Quantized attributes are
 * dequantized; other attributes are dropped; mirrored sources keep facing
 * outwards. Throws on a mesh with several materials (neither arena generator
 * emits one).
 */
export function mergeByMaterial(root: THREE.Object3D): THREE.Group {
  root.updateMatrixWorld(true);
  const groups = new Map<THREE.Material, Group>();
  const p = new THREE.Vector3();
  const n = new THREE.Vector3();
  const normalMatrix = new THREE.Matrix3();
  root.traverse((node) => {
    if (!(node instanceof THREE.Mesh)) return;
    if (Array.isArray(node.material)) throw new Error(`arena mesh ${node.name} has several materials`);
    const material = node.material as THREE.Material;
    let g = groups.get(material);
    if (!g) groups.set(material, (g = { material, positions: [], normals: [], indices: [] }));
    const geometry = node.geometry as THREE.BufferGeometry;
    const pos = geometry.getAttribute("position");
    const nrm = geometry.getAttribute("normal");
    normalMatrix.getNormalMatrix(node.matrixWorld);
    const base = g.positions.length / 3;
    for (let i = 0; i < pos.count; i++) {
      // fromBufferAttribute reads through getX/Y/Z, which undo normalized quantization.
      p.fromBufferAttribute(pos, i).applyMatrix4(node.matrixWorld);
      g.positions.push(p.x, p.y, p.z);
      if (nrm) n.fromBufferAttribute(nrm, i).applyMatrix3(normalMatrix).normalize();
      else n.set(0, 1, 0);
      g.normals.push(n.x, n.y, n.z);
    }
    const index = geometry.getIndex();
    const count = index ? index.count : pos.count;
    // A mirrored transform reverses the winding; three flips the face at draw time, a merged mesh must swap instead.
    const mirrored = node.matrixWorld.determinant() < 0;
    for (let t = 0; t + 2 < count; t += 3) {
      const [a, b, c] = [t, t + 1, t + 2].map((k) => base + (index ? index.getX(k) : k));
      g.indices.push(a, ...(mirrored ? [c, b] : [b, c]));
    }
  });
  const out = new THREE.Group();
  for (const g of groups.values()) {
    const geometry = new THREE.BufferGeometry();
    geometry.setAttribute("position", new THREE.Float32BufferAttribute(g.positions, 3));
    geometry.setAttribute("normal", new THREE.Float32BufferAttribute(g.normals, 3));
    geometry.setIndex(new THREE.Uint32BufferAttribute(g.indices, 1));
    geometry.computeBoundingBox();
    geometry.computeBoundingSphere();
    const mesh = new THREE.Mesh(geometry, g.material);
    mesh.name = g.material.name;
    out.add(mesh);
  }
  return out;
}
