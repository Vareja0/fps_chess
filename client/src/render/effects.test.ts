import * as THREE from "three";
import { describe, expect, test } from "vitest";
import type { Vec3 } from "../net/protocol";
import { BUMP, Effects, FLASH_RADIUS, INK_MARGIN, type FlashSource } from "./effects";

/** mulberry32: a small seeded generator, uniform in [0, 1). */
function mulberry32(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const effects = (seed = 1) => new Effects(mulberry32(seed));

/** A camera at `at` looking at `target`, matrices current. */
function cameraAt(at: Vec3, target: Vec3 = [0, 0, 0]): THREE.PerspectiveCamera {
  const c = new THREE.PerspectiveCamera();
  c.position.set(...at);
  c.lookAt(...target);
  c.updateMatrixWorld(true);
  return c;
}

const world = (at: Vec3, dir: Vec3): FlashSource => ({ type: "world", at, dir });
const part = (root: THREE.Object3D, name: string) => root.getObjectByName(name)!;
const mesh = (root: THREE.Object3D, name: string) => part(root, name) as THREE.Mesh;

/** The rim vertices (all but the centre) of a fan geometry, as radii and angles. */
function rim(m: THREE.Mesh): { r: number; a: number }[] {
  const pos = m.geometry.getAttribute("position");
  const out: { r: number; a: number }[] = [];
  for (let i = 1; i < pos.count; i++) out.push({ r: Math.hypot(pos.getX(i), pos.getY(i)), a: Math.atan2(pos.getY(i), pos.getX(i)) });
  return out;
}

const descendants = (o: THREE.Object3D) => {
  let n = 0;
  o.traverse(() => n++);
  return n;
};

/** The world-space +z of an object (a flat shape's normal). */
const normalOf = (o: THREE.Object3D) => new THREE.Vector3(0, 0, 1).transformDirection(o.matrixWorld);
const centreOf = (o: THREE.Object3D) => new THREE.Vector3().setFromMatrixPosition(o.matrixWorld);

describe("Effects flash shape (plan gunfire-effects D1)", () => {
  test("E1: round, inked layers: ink > outer > mid > core, flat and unoutlined", () => {
    const fx = effects();
    const flash = fx.flash(world([0, 1, 0], [0, 0, -1]), "pistol", 0);
    const [ink, outer, mid, core] = ["ink", "outer", "mid", "core"].map((n) => mesh(flash, n));
    for (const m of [ink, outer, mid, core]) {
      expect(m.material).toBeInstanceOf(THREE.MeshBasicMaterial);
      expect((m.material as THREE.Material).userData.outlineParameters).toEqual({ visible: false });
    }
    const [i, o, md, c] = [ink, outer, mid, core].map(rim);
    expect(i.length).toBeGreaterThanOrEqual(48);
    o.forEach((v, k) => {
      expect(i[k].r).toBeGreaterThanOrEqual(v.r + INK_MARGIN - 0.01);
      expect(v.r).toBeGreaterThan(md[k].r);
      expect(md[k].r).toBeGreaterThan(c[k].r);
      expect(Math.abs(v.r - 1)).toBeLessThanOrEqual(BUMP + 0.01); // round: bumps, no spikes
    });
  });

  test("E2: each shot gets its own bumps; a seed repeats them", () => {
    const shape = (seed: number) => rim(mesh(effects(seed).flash(world([0, 0, 0], [0, 0, -1]), "pistol", 0), "outer")).map((v) => v.r);
    expect(shape(1)).toEqual(shape(1));
    expect(shape(1)).not.toEqual(shape(2));
  });

  test("E7: bigger guns, bigger bangs", () => {
    expect(FLASH_RADIUS.heavy).toBeCloseTo(2 * FLASH_RADIUS.pistol, 9);
    expect(FLASH_RADIUS.shotgun).toBeGreaterThan(FLASH_RADIUS.assault_rifle);
    const fx = effects();
    const cam = cameraAt([5, 1, 0]);
    const f = fx.flash(world([0, 1, 0], [0, 0, -1]), "heavy", 0);
    fx.update(0, cam);
    expect(part(f, "bang").scale.x).toBeCloseTo(FLASH_RADIUS.heavy, 9);
  });
});

describe("Effects flash drawings (plan gunfire-effects D2, D3, D6)", () => {
  test("E3: three held drawings, then gone", () => {
    const fx = effects();
    const cam = cameraAt([5, 1, 0]);
    const f = fx.flash(world([0, 1, 0], [0, 0, -1]), "pistol", 1000);
    const R = FLASH_RADIUS.pistol;
    const bang = part(f, "bang");
    const flares = part(f, "flares");

    fx.update(1000, cam);
    expect(f.visible).toBe(true);
    expect(flares.visible).toBe(true);
    expect(flares.children.filter((c) => c.name === "flare")).toHaveLength(3);
    expect(bang.scale.x).toBeCloseTo(R, 9);
    const spin0 = part(f, "spin").rotation.z;

    fx.update(1035, cam);
    expect(flares.visible).toBe(false);
    expect(bang.scale.x).toBeCloseTo(0.7 * R, 9);
    const turned = Math.abs(part(f, "spin").rotation.z - spin0) * (180 / Math.PI);
    expect(turned).toBeGreaterThanOrEqual(20);
    expect(turned).toBeLessThanOrEqual(40);
    expect(mesh(f, "core").visible).toBe(true);

    fx.update(1065, cam);
    expect(bang.scale.x).toBeCloseTo(0.4 * R, 9);
    expect(mesh(f, "core").visible).toBe(false);

    fx.update(1090, cam);
    expect(f.visible).toBe(false);
  });

  test("E6: the muzzle light steps with the drawings and follows the latest flash", () => {
    const fx = effects();
    const cam = cameraAt([5, 1, 0]);
    expect(fx.light.intensity).toBe(0);
    const f = fx.flash(world([0, 1, 0], [0, 0, -1]), "pistol", 0);
    fx.update(0, cam);
    expect(fx.light.intensity).toBe(6);
    expect(fx.light.position.distanceTo(centreOf(f))).toBeLessThan(1e-9);
    fx.update(35, cam);
    expect(fx.light.intensity).toBe(3);
    fx.update(65, cam);
    expect(fx.light.intensity).toBe(0);
    const g = fx.flash(world([3, 1, 3], [1, 0, 0]), "pistol", 70);
    fx.update(70, cam);
    expect(fx.light.intensity).toBe(6);
    expect(fx.light.position.distanceTo(centreOf(g))).toBeLessThan(1e-9);
    fx.update(200, cam);
    expect(fx.light.intensity).toBe(0);
  });
});

describe("Effects flash placement (plan gunfire-effects D4, D5)", () => {
  test("E4: the bang faces the camera, the flares run along the shot, the centre clears the shooter", () => {
    const fx = effects();
    const cam = cameraAt([6, 2, -3], [0, 1, -1]);
    const f = fx.flash(world([0, 1, 0], [0, 0, -1]), "pistol", 0);
    fx.update(0, cam);
    const centre = centreOf(f);
    expect(centre.distanceTo(new THREE.Vector3(0, 1, -FLASH_RADIUS.pistol))).toBeLessThan(1e-9);
    const toCam = cam.position.clone().sub(centre).normalize();
    expect(normalOf(part(f, "spin")).dot(toCam)).toBeGreaterThan(0.999);
    const along = new THREE.Vector3(1, 0, 0).transformDirection(part(f, "flares").matrixWorld);
    expect(along.dot(new THREE.Vector3(0, 0, -1))).toBeGreaterThan(0.999);
    // The flare plane is turned towards the camera as far as it can be.
    const flareNormal = normalOf(part(f, "flares"));
    expect(flareNormal.dot(toCam)).toBeGreaterThan(0);
  });

  test("E4: a camera right on the shot line leaves everything finite", () => {
    const fx = effects();
    const cam = cameraAt([0, 1, 5], [0, 1, -10]);
    const f = fx.flash(world([0, 1, 0], [0, 0, -1]), "pistol", 0);
    fx.update(0, cam);
    f.traverse((o) => {
      for (const v of o.matrixWorld.elements) expect(Number.isFinite(v)).toBe(true);
    });
  });

  test("E5: an attached flash rides the gun without being its child", () => {
    const fx = effects();
    const cam = cameraAt([0, 2, 5]);
    const gun = new THREE.Group();
    const holder = new THREE.Group().add(gun);
    holder.position.set(1, 2, 3);
    gun.position.set(0.2, -0.1, -0.3);
    const local: Vec3 = [0, 0, -0.5];
    const f = fx.flash({ type: "attached", obj: gun, local }, "smg", 0);
    fx.update(0, cam);
    gun.updateWorldMatrix(true, false);
    expect(centreOf(f).distanceTo(gun.localToWorld(new THREE.Vector3(...local)))).toBeLessThan(1e-9);
    holder.position.set(-4, 2, 0);
    holder.rotation.y = 1;
    fx.update(10, cam);
    gun.updateWorldMatrix(true, false);
    expect(centreOf(f).distanceTo(gun.localToWorld(new THREE.Vector3(...local)))).toBeLessThan(1e-9);
    const shot = new THREE.Vector3(0, 0, -1).transformDirection(gun.matrixWorld);
    expect(new THREE.Vector3(1, 0, 0).transformDirection(part(f, "flares").matrixWorld).dot(shot)).toBeGreaterThan(0.999);
    let parent = f.parent;
    while (parent) {
      expect(parent).not.toBe(gun);
      parent = parent.parent;
    }
  });

  test("E8: the flash pool never grows; a fifth flash reuses the oldest", () => {
    const fx = effects();
    const fresh = descendants(fx.group);
    const shots = Array.from({ length: 5 }, (_, k) => fx.flash(world([k, 1, 0], [0, 0, -1]), "pistol", k));
    expect(shots[4]).toBe(shots[0]);
    expect(new Set(shots.slice(0, 4)).size).toBe(4);
    for (let k = 0; k < 20; k++) fx.flash(world([0, 1, 0], [0, 0, -1]), "heavy", 10 + k);
    fx.update(30, cameraAt([5, 1, 0]));
    expect(descendants(fx.group)).toBe(fresh);
  });
});
