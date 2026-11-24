// Merging an arena model's meshes by material (plan render-performance D1).
import * as THREE from "three";
import { describe, expect, test } from "vitest";
import { mergeByMaterial } from "./arenaMerge";

/** One triangle (indexed) in the xz plane, facing +y. */
function triangle(): THREE.BufferGeometry {
  const g = new THREE.BufferGeometry();
  g.setAttribute("position", new THREE.Float32BufferAttribute([0, 0, 0, 0, 0, 1, 1, 0, 0], 3));
  g.setAttribute("normal", new THREE.Float32BufferAttribute([0, 1, 0, 0, 1, 0, 0, 1, 0], 3));
  g.setIndex([0, 1, 2]);
  return g;
}

/** A mesh under a parent placed at `pos`, turned `rotY` and scaled `scale`. */
function placed(root: THREE.Object3D, geometry: THREE.BufferGeometry, material: THREE.Material, pos: THREE.Vector3Tuple, rotY = 0, scale: THREE.Vector3Tuple = [1, 1, 1]): THREE.Mesh {
  const parent = new THREE.Group();
  parent.position.set(...pos);
  parent.rotation.y = rotY;
  parent.scale.set(...scale);
  const mesh = new THREE.Mesh(geometry, material);
  parent.add(mesh);
  root.add(parent);
  return mesh;
}

/** Every vertex of `mesh` in world space. */
function worldPoints(mesh: THREE.Mesh): THREE.Vector3[] {
  mesh.updateWorldMatrix(true, false);
  const pos = mesh.geometry.getAttribute("position");
  return Array.from({ length: pos.count }, (_, i) => new THREE.Vector3().fromBufferAttribute(pos, i).applyMatrix4(mesh.matrixWorld));
}

const meshes = (g: THREE.Object3D) => g.children as THREE.Mesh[];

describe("mergeByMaterial", () => {
  const A = new THREE.MeshStandardMaterial({ name: "stone" });
  const B = new THREE.MeshStandardMaterial({ name: "wood" });

  test("A1: one mesh per material, every vertex where it was drawn", () => {
    const root = new THREE.Group();
    const sources = [
      placed(root, triangle(), A, [1, 2, 3], 0.5, [2, 1, 2]),
      placed(root, triangle(), B, [-4, 0, 0], 1.2),
      placed(root, triangle(), A, [0, 0, 9], -0.7),
    ];
    root.updateMatrixWorld(true);
    const expected = { stone: [...worldPoints(sources[0]), ...worldPoints(sources[2])], wood: worldPoints(sources[1]) };

    const merged = mergeByMaterial(root);
    const out = meshes(merged);
    expect(out.map((m) => m.material)).toEqual([A, B]);
    expect(out.map((m) => m.name)).toEqual(["stone", "wood"]);
    for (const m of out) {
      const pos = m.geometry.getAttribute("position");
      const want = expected[m.name as "stone" | "wood"];
      expect(pos.count).toBe(want.length);
      want.forEach((p, i) => {
        expect(pos.getX(i)).toBeCloseTo(p.x, 6);
        expect(pos.getY(i)).toBeCloseTo(p.y, 6);
        expect(pos.getZ(i)).toBeCloseTo(p.z, 6);
      });
      // Indices point into the merged vertices, each source's shifted by those before it.
      expect(Array.from(m.geometry.getIndex()!.array)).toEqual(m.name === "stone" ? [0, 1, 2, 3, 4, 5] : [0, 1, 2]);
      // Normals: unit length, still up (rotations about y and a uniform xz scale keep them so).
      const n = m.geometry.getAttribute("normal");
      for (let i = 0; i < n.count; i++) {
        expect(Math.hypot(n.getX(i), n.getY(i), n.getZ(i))).toBeCloseTo(1, 6);
        expect(n.getY(i)).toBeCloseTo(1, 6);
      }
    }
  });

  test("A2: quantized (normalized Int16) positions come back dequantized", () => {
    const g = triangle();
    // 0..32767 normalized to 0..1, scaled back up by the node (as meshopt does).
    g.setAttribute("position", new THREE.BufferAttribute(new Int16Array([0, 0, 0, 0, 0, 32767, 32767, 0, 0]), 3, true));
    const root = new THREE.Group();
    placed(root, g, A, [0, 0, 0], 0, [4, 4, 4]);
    const pos = meshes(mergeByMaterial(root))[0].geometry.getAttribute("position");
    expect(pos.array).toBeInstanceOf(Float32Array);
    expect([pos.getX(1), pos.getZ(1), pos.getX(2)].map((v) => +v.toFixed(4))).toEqual([0, 4, 4]);
  });

  test("A3: the merged model covers exactly the source's bounds", () => {
    const root = new THREE.Group();
    placed(root, triangle(), A, [1, 2, 3], 0.5, [2, 1, 2]);
    placed(root, triangle(), B, [-4, 0, 0], 1.2);
    root.updateMatrixWorld(true);
    // Precise: from the vertices, not each mesh's turned bounding box (an overestimate).
    const before = new THREE.Box3().setFromObject(root, true);
    const after = new THREE.Box3().setFromObject(mergeByMaterial(root));
    expect(after.min.distanceTo(before.min)).toBeLessThan(1e-6);
    expect(after.max.distanceTo(before.max)).toBeLessThan(1e-6);
  });

  test("A4: extra attributes are dropped, a non-indexed source is indexed, an empty root merges to nothing", () => {
    const g = triangle().toNonIndexed();
    g.setAttribute("uv", new THREE.Float32BufferAttribute([0, 0, 0, 1, 1, 0], 2));
    const root = new THREE.Group();
    placed(root, g, A, [0, 0, 0]);
    const m = meshes(mergeByMaterial(root))[0];
    expect(Object.keys(m.geometry.attributes).sort()).toEqual(["normal", "position"]);
    expect(Array.from(m.geometry.getIndex()!.array)).toEqual([0, 1, 2]);
    expect(m.geometry.boundingSphere).not.toBeNull();
    expect(meshes(mergeByMaterial(new THREE.Group()))).toEqual([]);
  });

  test("A5: a mirrored piece still faces outwards", () => {
    const root = new THREE.Group();
    placed(root, triangle(), A, [0, 0, 0], 0, [-1, 1, 1]);
    const m = meshes(mergeByMaterial(root))[0];
    const pos = m.geometry.getAttribute("position");
    const [a, b, c] = Array.from(m.geometry.getIndex()!.array).map((i) => new THREE.Vector3().fromBufferAttribute(pos, i));
    const face = b.clone().sub(a).cross(c.clone().sub(a)).normalize();
    const normal = new THREE.Vector3().fromBufferAttribute(m.geometry.getAttribute("normal"), 0);
    expect(face.dot(normal)).toBeCloseTo(1, 6);
  });
});

describe("mergeByMaterial: transforms and meshopt-style attributes (code review)", () => {
  const A = new THREE.MeshStandardMaterial({ name: "stone" });

  test("A6: normals go through the normal matrix (non-uniform scale bends a slanted normal)", () => {
    const g = triangle();
    const slant = new THREE.Vector3(1, 1, 0).normalize();
    g.setAttribute("normal", new THREE.Float32BufferAttribute([...slant.toArray(), ...slant.toArray(), ...slant.toArray()], 3));
    const root = new THREE.Group();
    const src = placed(root, g, A, [0, 0, 0], 0.3, [1, 3, 1]);
    root.updateMatrixWorld(true);
    const want = slant.clone().applyMatrix3(new THREE.Matrix3().getNormalMatrix(src.matrixWorld)).normalize();
    const n = meshes(mergeByMaterial(root))[0].geometry.getAttribute("normal");
    expect([n.getX(0), n.getY(0), n.getZ(0)].map((v) => +v.toFixed(6))).toEqual(want.toArray().map((v) => +v.toFixed(6)));
  });

  test("A7: normalized Int8 normals and interleaved positions are read as meshopt leaves them", () => {
    const g = new THREE.BufferGeometry();
    // Interleaved [x, y, z, pad] Float32 positions, as GLTFLoader builds for interleaved buffers.
    const buffer = new THREE.InterleavedBuffer(new Float32Array([0, 0, 0, 9, 0, 0, 1, 9, 1, 0, 0, 9]), 4);
    g.setAttribute("position", new THREE.InterleavedBufferAttribute(buffer, 3, 0));
    // -128 denormalizes to -1 (clamped), so (-128, 127) reads as (-1, 1): a raw read would tilt it.
    g.setAttribute("normal", new THREE.BufferAttribute(new Int8Array([-128, 127, 0, -128, 127, 0, -128, 127, 0]), 3, true));
    g.setIndex([0, 1, 2]);
    const root = new THREE.Group();
    placed(root, g, A, [2, 0, 0]);
    const m = meshes(mergeByMaterial(root))[0].geometry;
    const pos = m.getAttribute("position");
    expect([pos.getX(2), pos.getY(2), pos.getZ(2)]).toEqual([3, 0, 0]);
    const n = m.getAttribute("normal");
    expect([n.getX(0), n.getY(0), n.getZ(0)].map((v) => +v.toFixed(4))).toEqual([-0.7071, 0.7071, 0]);
  });
});
