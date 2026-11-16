import { describe, expect, test } from "vitest";
import * as THREE from "three";
import { gradientMap, toonify, toonMaterial } from "./toon";

describe("gradientMap", () => {
  test("three flat steps, no blending between them", () => {
    const map = gradientMap();
    const data = map.image.data as Uint8Array;
    expect([map.image.width, map.image.height]).toEqual([3, 1]);
    expect(data[0]).toBeLessThan(data[1]);
    expect(data[1]).toBeLessThan(data[2]);
    // Dark look (#32): a deep shadow band, so the cel steps read dramatic.
    expect(data[0]).toBeLessThanOrEqual(50);
    expect(map.minFilter).toBe(THREE.NearestFilter);
    expect(map.magFilter).toBe(THREE.NearestFilter);
    expect(map.generateMipmaps).toBe(false);
    expect(gradientMap()).toBe(map);
  });
});

describe("toonMaterial", () => {
  test("a toon material in that colour with the shared gradient map, cached", () => {
    const m = toonMaterial(0x123456);
    expect(m).toBeInstanceOf(THREE.MeshToonMaterial);
    expect(m.color.getHex()).toBe(0x123456);
    expect(m.gradientMap).toBe(gradientMap());
    expect(toonMaterial(0x123456)).toBe(m);
  });
});

describe("toonify", () => {
  test("every mesh, nested or not, textured or not, gets the same toon material", () => {
    const textured = new THREE.MeshStandardMaterial({ map: new THREE.Texture() });
    const plain = new THREE.MeshStandardMaterial({ color: 0xff0000 });
    const a = new THREE.Mesh(new THREE.BoxGeometry(), textured);
    const b = new THREE.Mesh(new THREE.BoxGeometry(), plain);
    const root = new THREE.Group().add(a, new THREE.Group().add(b));

    expect(toonify(root, 0xabcdef)).toBe(root);
    expect(a.material).toBe(toonMaterial(0xabcdef));
    expect(b.material).toBe(toonMaterial(0xabcdef));
    expect(a.material).not.toBe(textured);
  });
});
