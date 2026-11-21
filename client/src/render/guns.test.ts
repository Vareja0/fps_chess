import { describe, expect, test } from "vitest";
import * as THREE from "three";
import { BORE_HEIGHT, fitGun, GUN_SCALE, gunMaterialColor, gunMuzzle, GUN_MODEL } from "./guns";
import { weaponMesh, weaponModelSize } from "./meshes";

describe("gun models", () => {
  test("every weapon but the SMG has a model (#24)", () => {
    expect(GUN_MODEL).toEqual({
      pistol: "guns/pistol.glb",
      shotgun: "guns/shotgun.glb",
      smg: null,
      assault_rifle: "guns/assault_rifle.glb",
      heavy: "guns/heavy.glb",
    });
  });

  test("material colours map to the toon palette", () => {
    expect(gunMaterialColor([0.01, 0.01, 0.01], "pistol")).toBe(0x2e3036); // near-black: metal
    expect(gunMaterialColor([0.27, 0.21, 0.15], "shotgun")).toBe(0x8a5a3c); // brown: wood
    expect(gunMaterialColor([1, 1, 1], "pistol")).toBe(0x6b6f78); // default white: the gun's body colour
    expect(gunMaterialColor([0.8, 0.8, 0.8], "assault_rifle")).toBe(0x3f4a3a);
  });

  test("gun models are drawn bigger than the placeholder boxes", () => {
    expect(GUN_SCALE).toBe(1.3);
  });

  test("a gun is turned to point forward, scaled to its length and centred", () => {
    // A 10-unit gun along +x (muzzle at +x), 3 high, 1 thick.
    const muzzle = new THREE.Mesh(new THREE.BoxGeometry(1, 1, 1));
    muzzle.position.set(4.5, 0, 0);
    const body = new THREE.Mesh(new THREE.BoxGeometry(10, 3, 1));
    const gun = new THREE.Group().add(body, muzzle);
    const fitted = fitGun(gun, "assault_rifle");
    fitted.updateMatrixWorld(true);
    const box = new THREE.Box3().setFromObject(fitted);
    const size = box.getSize(new THREE.Vector3());
    expect(size.z).toBeCloseTo(weaponModelSize("assault_rifle")[2] * GUN_SCALE, 5); // length along forward
    expect(size.x).toBeCloseTo(0.05 * GUN_SCALE, 5); // thickness sideways
    expect(size.y).toBeCloseTo(0.15 * GUN_SCALE, 5);
    const centre = box.getCenter(new THREE.Vector3());
    centre.toArray().forEach((v) => expect(v).toBeCloseTo(0, 5));
    // The muzzle (old +x end) now points down -z (camera forward).
    const m = new THREE.Vector3();
    muzzle.getWorldPosition(m);
    expect(m.z).toBeLessThan(-0.2);
  });

  test("a gun whose barrel is not mid-height: the muzzle sits at its bore (the pistol's slide is high)", () => {
    expect(BORE_HEIGHT.pistol).toBeCloseTo(0.684, 3); // measured on pistol.glb: bore ring centre 1.645 in 0.278..2.278
    // A 10-unit gun along +x, 3 high: the bore at 0.684 of the height is 0.552 above mid-height.
    const fitted = fitGun(new THREE.Group().add(new THREE.Mesh(new THREE.BoxGeometry(10, 3, 1))), "pistol");
    const s = (weaponModelSize("pistol")[2] * GUN_SCALE) / 10;
    const m = gunMuzzle(fitted);
    expect(m[0]).toBeCloseTo(0, 5);
    expect(m[1]).toBeCloseTo((0.684 - 0.5) * 3 * s, 3);
    expect(m[2]).toBeCloseTo(-5 * s, 5);
    // Guns without a measured bore keep the front face centre.
    expect(gunMuzzle(fitGun(new THREE.Group().add(new THREE.Mesh(new THREE.BoxGeometry(10, 3, 1))), "heavy"))[1]).toBeCloseTo(0, 5);
  });

  test("the muzzle is the front face center: fitted gun and placeholder box", () => {
    // A 10-unit gun along +x, 3 high, 1 thick — the same shape as above.
    const gun = new THREE.Group().add(new THREE.Mesh(new THREE.BoxGeometry(10, 3, 1)));
    const fitted = fitGun(gun, "assault_rifle");
    const ar = weaponModelSize("assault_rifle");
    const mm = gunMuzzle(fitted);
    expect(mm[0]).toBeCloseTo(0, 5);
    expect(mm[1]).toBeCloseTo(0, 5);
    expect(mm[2]).toBeCloseTo((-ar[2] * GUN_SCALE) / 2, 5);
    // The placeholder box is centred too: its front face centre is -size/2.
    const mb = gunMuzzle(weaponMesh("pistol"));
    expect(mb[0]).toBeCloseTo(0, 5);
    expect(mb[1]).toBeCloseTo(0, 5);
    expect(mb[2]).toBeCloseTo(-weaponModelSize("pistol")[2] / 2, 5);
  });
});
