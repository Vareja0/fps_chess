import * as THREE from "three";
import { describe, expect, test } from "vitest";
import type { Vec3, WeaponKind } from "../net/protocol";
import { BUMP, DUST_MS, Effects, FLASH_RADIUS, FOOT_SIDE, INK_MARGIN, MARK_SIZE, RING_RADIUS, TRACER_LOOK, type FlashSource } from "./effects";
import { EFFECTS } from "./palette";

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

  test("E1: flat layers are stacked by draw order, not depth (no z-fighting at range)", () => {
    const fx = effects();
    const flash = fx.flash(world([0, 1, 0], [0, 0, -1]), "pistol", 0);
    const order = ["ink", "outer", "mid", "core"].map((n) => mesh(flash, n));
    for (let k = 1; k < order.length; k++) expect(order[k].renderOrder).toBeGreaterThan(order[k - 1].renderOrder);
    const layered: THREE.Mesh[] = [];
    // Puffs and casings are solid 3D, drawn with depth (plan bullet-effects D9); the rest are flat layers.
    fx.group.traverse((o) => o instanceof THREE.Mesh && o.name !== "puff" && o.parent?.name !== "casing" && layered.push(o));
    for (const m of layered) {
      expect((m.material as THREE.Material).depthWrite).toBe(false);
      expect(m.renderOrder).toBeGreaterThan(0);
    }
    for (const f of part(flash, "flares").children) {
      const [ink, outer] = f.children as THREE.Mesh[];
      expect(outer.renderOrder).toBeGreaterThan(ink.renderOrder);
    }
    fx.impact([0, 0, 0], [0, 0, -1], { type: "body", color: 0x123456 }, "pistol", 0);
    const spark = fx.group.getObjectByName("spark")!;
    const face = mesh(spark, "face");
    const ink = spark.children.find((c) => c !== face) as THREE.Mesh;
    expect(face.renderOrder).toBeGreaterThan(ink.renderOrder);
    expect((face.material as THREE.Material).depthWrite).toBe(false);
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
    expect(flareNormal.dot(toCam)).toBeGreaterThan(0.5);
  });

  test("E4: a camera right on the shot line leaves everything finite", () => {
    const fx = effects();
    const cam = cameraAt([0, 1, 5], [0, 1, -10]);
    const f = fx.flash(world([0, 1, 0], [0, 0, -1]), "pistol", 0);
    fx.update(0, cam);
    f.traverse((o) => {
      for (const v of o.matrixWorld.elements) expect(Number.isFinite(v)).toBe(true);
    });
    // The flares still run along the shot, on a proper (square, unit) plane.
    const m = part(f, "flares").matrixWorld;
    const [x, y, z] = [0, 1, 2].map((i) => new THREE.Vector3().setFromMatrixColumn(m, i).normalize());
    expect(x.dot(new THREE.Vector3(0, 0, -1))).toBeGreaterThan(0.999);
    expect(Math.abs(x.dot(z))).toBeLessThan(1e-9);
    expect(Math.abs(y.dot(z))).toBeLessThan(1e-9);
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
    // Half a bang radius in front of the barrel, so it does not cover the gun.
    const ahead = () => {
      gun.updateWorldMatrix(true, false);
      return gun.localToWorld(new THREE.Vector3(local[0], local[1], local[2] - 0.5 * FLASH_RADIUS.smg));
    };
    fx.update(0, cam);
    expect(centreOf(f).distanceTo(ahead())).toBeLessThan(1e-9);
    holder.position.set(-4, 2, 0);
    holder.rotation.y = 1;
    fx.update(10, cam);
    expect(centreOf(f).distanceTo(ahead())).toBeLessThan(1e-9);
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

describe("Effects tracer (plans gunfire-effects D8, bullet-effects D1, D2)", () => {
  /** The strip's two ends in the world: x 0 and x 1 of the tracer object. */
  const ends = (t: THREE.Object3D) => [new THREE.Vector3(0, 0, 0).applyMatrix4(t.matrixWorld), new THREE.Vector3(1, 0, 0).applyMatrix4(t.matrixWorld)];

  test("E1: a short inked strip flies from the origin along the shot at 200 m/s and is gone once its tail reaches the end", () => {
    const fx = effects();
    const cam = cameraAt([5, 3, 2]);
    const origin: Vec3 = [1, 1.5, 0];
    const dir: Vec3 = [0, 0.6, -0.8];
    const t = fx.tracer(origin, dir, 10, "pistol", 0);
    const along = (d: number) => new THREE.Vector3(...origin).addScaledVector(new THREE.Vector3(...dir), d);
    fx.update(20, cam); // head 4 m, tail 4 − 1.2 = 2.8 m
    const [a, b] = ends(t);
    expect(a.distanceTo(along(2.8))).toBeLessThan(1e-6);
    expect(b.distanceTo(along(4))).toBeLessThan(1e-6);
    fx.update(52, cam); // head at the end (10 m), tail 9.2 m
    const [c, d] = ends(t);
    expect(c.distanceTo(along(9.2))).toBeLessThan(1e-6);
    expect(d.distanceTo(along(10))).toBeLessThan(1e-6);
    fx.update(57, cam); // tail reached the end at 56 ms
    expect(t.visible).toBe(false);
  });

  test("E2: each gun's tracer has its own width and tint, with a wider dark ink strip behind; never outlined", () => {
    const fx = effects();
    const cam = cameraAt([5, 3, 2]);
    const width = (w: WeaponKind) => {
      const t = fx.tracer([0, 1, 0], [0, 0, -1], 30, w, 0);
      fx.update(20, cam);
      const face = mesh(t, "face");
      const ink = mesh(t, "ink");
      expect((face.material as THREE.MeshBasicMaterial).color.getHex()).toBe(TRACER_LOOK[w].tint);
      expect((ink.material as THREE.MeshBasicMaterial).color.getHex()).toBe(EFFECTS.tracerInk);
      expect(ink.scale.y).toBeGreaterThan(face.scale.y);
      for (const m of [face, ink]) expect((m.material as THREE.Material).userData.outlineParameters).toEqual({ visible: false });
      return t.scale.y;
    };
    expect(width("heavy")).toBeCloseTo(TRACER_LOOK.heavy.width, 9);
    expect(width("smg")).toBeCloseTo(TRACER_LOOK.smg.width, 9);
    expect(TRACER_LOOK.heavy.width).toBeGreaterThan(TRACER_LOOK.smg.width);
    expect(new Set((["pistol", "smg", "assault_rifle", "heavy", "shotgun"] as const).map((w) => TRACER_LOOK[w].tint)).size).toBe(5);
  });

  test("E1: a shot of length 0 never shows; seen from its own line the strip stays finite", () => {
    const fx = effects();
    const zero = fx.tracer([0, 1, 0], [0, 0, -1], 0, "pistol", 0);
    fx.update(1, cameraAt([5, 3, 2]));
    expect(zero.visible).toBe(false);
    const t = fx.tracer([0, 1, 0], [0, 0, -1], 30, "pistol", 0);
    fx.update(20, cameraAt([0, 1, 2], [0, 1, -10]));
    for (const v of t.matrixWorld.elements) expect(Number.isFinite(v)).toBe(true);
    expect(t.visible).toBe(true);
  });
});

describe("Effects impacts (plan gunfire-effects D9–D11)", () => {
  const visibleNamed = (fx: Effects, name: string) => {
    const out: THREE.Object3D[] = [];
    fx.group.traverse((o) => o.name === name && o.visible && out.push(o));
    return out;
  };
  const at: Vec3 = [2, 1, -5];
  const dir: Vec3 = [0, 0, -1];

  test("E10: a pistol shot into a wall throws 6 sparks off it, falling, and 2–3 growing puffs; gone by 250 ms", () => {
    const fx = effects();
    const cam = cameraAt([5, 3, 2]);
    fx.impact(at, dir, { type: "world" }, "pistol", 0);
    fx.update(0, cam);
    const sparks = visibleNamed(fx, "spark");
    const puffs = visibleNamed(fx, "puff");
    expect(sparks).toHaveLength(6);
    expect(puffs.length).toBeGreaterThanOrEqual(2);
    expect(puffs.length).toBeLessThanOrEqual(3);
    for (const p of puffs) expect(p.position.distanceTo(new THREE.Vector3(...at))).toBeLessThanOrEqual(0.08 + 1e-9);
    const sizes0 = puffs.map((p) => p.scale.x);

    const ys: number[][] = [];
    for (const t of [0, 100, 200]) {
      fx.update(t, cam);
      ys.push(sparks.map((s) => s.position.y));
      if (t > 0) {
        for (const s of sparks) expect(s.position.clone().sub(new THREE.Vector3(...at)).dot(new THREE.Vector3(...dir))).toBeLessThan(0);
      }
    }
    sparks.forEach((_, k) => expect(ys[2][k] - ys[1][k]).toBeLessThan(ys[1][k] - ys[0][k])); // gravity
    puffs.forEach((p, k) => expect(p.scale.x).toBeGreaterThan(sizes0[k]));

    fx.update(250, cam);
    expect(visibleNamed(fx, "spark")).toHaveLength(0);
    expect(visibleNamed(fx, "puff")).toHaveLength(0);
  });

  test("E10: a shotgun pellet gives 2 sparks and 1 puff", () => {
    const fx = effects();
    fx.impact(at, dir, { type: "world" }, "shotgun", 0);
    fx.update(0, cameraAt([5, 3, 2]));
    expect(visibleNamed(fx, "spark")).toHaveLength(2);
    expect(visibleNamed(fx, "puff")).toHaveLength(1);
  });

  test("E5: a body hit draws a hit burst in the piece's colour, no sparks, smoke or mark, and flashes the body for 80 ms", () => {
    const fx = effects();
    const cam = cameraAt([5, 3, 2]);
    fx.impact(at, dir, { type: "body", color: 0x6e2a3a }, "assault_rifle", 0, { delayMs: 0, surface: { kind: "box", normal: [0, 0, 1] } });
    fx.update(10, cam);
    const bursts = visibleNamed(fx, "burst");
    expect(bursts).toHaveLength(1);
    expect((mesh(bursts[0], "face").material as THREE.MeshBasicMaterial).color.getHex()).toBe(0x6e2a3a);
    expect((mesh(bursts[0], "ink").material as THREE.MeshBasicMaterial).color.getHex()).toBe(EFFECTS.flashCore);
    expect(bursts[0].position.distanceTo(new THREE.Vector3(...at))).toBeLessThan(1e-9);
    expect(visibleNamed(fx, "spark")).toHaveLength(0);
    expect(visibleNamed(fx, "puff")).toHaveLength(0);
    expect(visibleNamed(fx, "mark")).toHaveLength(0);
    expect(fx.bodyFlashing(10)).toBe(true);
    expect(fx.bodyFlashing(79)).toBe(true);
    expect(fx.bodyFlashing(81)).toBe(false);
    fx.update(151, cam);
    expect(visibleNamed(fx, "burst")).toHaveLength(0);
  });

  test("E5: two body hits in flight flash at each arrival; a later-scheduled one does not cancel an earlier one", () => {
    const fx = effects();
    fx.impact(at, dir, { type: "body", color: 0x6e2a3a }, "pistol", 0, { delayMs: 100 });
    fx.impact(at, dir, { type: "body", color: 0x6e2a3a }, "pistol", 10, { delayMs: 300 }); // lands later
    expect(fx.bodyFlashing(120)).toBe(true); // the first still flashes
    expect(fx.bodyFlashing(250)).toBe(false);
    expect(fx.bodyFlashing(320)).toBe(true); // and the second
  });

  test("E5: a delayed body hit flashes only once its tracer arrives", () => {
    const fx = effects();
    fx.impact(at, dir, { type: "body", color: 0x6e2a3a }, "pistol", 0, { delayMs: 100 });
    expect(fx.bodyFlashing(50)).toBe(false);
    expect(fx.bodyFlashing(120)).toBe(true);
    fx.clear();
    expect(fx.bodyFlashing(120)).toBe(false);
  });

  test("E11: an item past its time is free again even if no frame ran", () => {
    const fx = effects();
    // A 10 m pistol tracer lives (10 + 1.2) / 200 s = 56 ms.
    const first = fx.tracer([0, 1, 0], [0, 0, -1], 10, "pistol", 0);
    const busy = Array.from({ length: 47 }, (_, k) => fx.tracer([0, 1, 0], [0, 0, -1], 10, "pistol", 10 + k / 10));
    expect(busy).not.toContain(first);
    // 56 ms after the first, it is the one taken; the others are still showing.
    expect(fx.tracer([0, 1, 0], [0, 0, -1], 10, "pistol", 56)).toBe(first);
  });

  test("E11: pools never grow; clear() hides everything and darkens the light", () => {
    const fx = effects();
    const cam = cameraAt([5, 3, 2]);
    const fresh = descendants(fx.group);
    for (let k = 0; k < 500; k++) {
      fx.tracer([0, 1, 0], [0, 0, -1], 20, "heavy", k);
      fx.impact(at, dir, { type: "world" }, "heavy", k);
      // Plan bullet-effects E8: delayed impacts with marks and chips, floor dirt, hit bursts and casings too.
      fx.impact(at, dir, { type: "world" }, "shotgun", k, { delayMs: 50, surface: { kind: "box", normal: [0, 0, 1] } });
      fx.impact([0, 0, -5], dir, { type: "world" }, "pistol", k, { delayMs: 0, surface: { kind: "floor", normal: [0, 1, 0] } });
      fx.impact(at, dir, { type: "body", color: 0x6e2a3a }, "pistol", k, { delayMs: 20 });
      fx.casing([0, 1.5, 0], [2, 1.5, 0], k);
      if (k % 10 === 0) fx.flash(world([0, 1, 0], [0, 0, -1]), "heavy", k);
      fx.update(k, cam);
    }
    expect(descendants(fx.group)).toBe(fresh);
    fx.clear();
    expect(fx.light.intensity).toBe(0);
    for (const c of fx.group.children) if (c !== fx.light) expect(c.visible).toBe(false);
  });
});

describe("Effects walk dust (plan walk-dust D2–D5)", () => {
  const balls = (fx: Effects) => {
    const out: THREE.Mesh[] = [];
    fx.group.traverse((o) => o.name === "puff" && o.visible && out.push(o as THREE.Mesh));
    return out;
  };
  const colour = (m: THREE.Mesh) => (m.material as THREE.MeshToonMaterial).color.getHex();
  const feet = new THREE.Vector3(1, 0, -2);
  const cam = cameraAt([4, 2, 3]);

  test("W5: a footstep kicks one puff beside the foot, alternating feet; it pops in, skids back slowing, and shrinks away", () => {
    const fx = effects();
    fx.footstep(feet.toArray() as Vec3, [1, 0], 0);
    fx.update(0, cam);
    const [b] = balls(fx);
    expect(balls(fx)).toHaveLength(1);
    expect(colour(b)).toBe(EFFECTS.dust);
    expect(Math.abs(b.position.z - feet.z)).toBeCloseTo(FOOT_SIDE, 9); // beside the walk (+x), on one side
    expect(b.position.y).toBeCloseTo(feet.y + 0.03, 9);
    const side = Math.sign(b.position.z - feet.z);
    const at = (t: number) => (fx.update(t, cam), { pos: b.position.clone(), size: b.scale.x });
    const s0 = at(0).size;
    const p30 = at(30);
    const p60 = at(60);
    expect(p30.size).toBeGreaterThan(s0); // popping in
    expect(p60.size).toBeGreaterThanOrEqual(0.08);
    expect(p60.size).toBeLessThanOrEqual(0.12);
    const p150 = at(150);
    expect(p150.size).toBeGreaterThanOrEqual(p60.size); // holds puffy, swelling a little
    expect(p150.size).toBeLessThanOrEqual(p60.size * 1.1 + 1e-9);
    // Then vanishes eased, not linearly: slow to start, fastest mid-way, tapering at the end.
    const size = [180, 220, 270, 310, 360, 399].map((t) => at(t).size);
    const drop = (k: number) => size[k] - size[k + 1];
    expect(drop(0)).toBeGreaterThan(0);
    expect(drop(2)).toBeGreaterThan(drop(0) * 1.5);
    expect(drop(2)).toBeGreaterThan(drop(4) * 1.5);
    const p200 = at(200);
    const p340 = at(340);
    expect(p200.pos.x).toBeLessThan(p60.pos.x); // skids back, against the walk
    expect(p200.pos.y).toBeGreaterThan(p60.pos.y);
    expect(p60.pos.x - p200.pos.x).toBeGreaterThan(p200.pos.x - p340.pos.x); // slowing
    fx.update(DUST_MS, cam);
    expect(balls(fx)).toHaveLength(0);
    // The next step puffs beside the other foot.
    fx.footstep(feet.toArray() as Vec3, [1, 0], 1000);
    fx.update(1000, cam);
    expect(Math.sign(balls(fx)[0].position.z - feet.z)).toBe(-side);
  });

  test("W6: a landing spreads a ring of puffs, more when hard; out along the ground, slowing, shrinking away", () => {
    for (const [fall, n] of [[5, 6], [9, 8]] as const) {
      const fx = effects();
      fx.landing(feet.toArray() as Vec3, fall, 0);
      fx.update(0, cam);
      const b = balls(fx);
      expect(b).toHaveLength(n);
      const flat = (m: THREE.Mesh) => Math.hypot(m.position.x - feet.x, m.position.z - feet.z);
      for (const m of b) expect(Math.abs(flat(m) - RING_RADIUS)).toBeLessThan(1e-6);
      for (const m of b) expect(colour(m)).toBe(EFFECTS.dust);
      // Evenly round the ring.
      const angles = b.map((m) => Math.atan2(m.position.z - feet.z, m.position.x - feet.x)).sort((x, y) => x - y);
      angles.forEach((a, k) => {
        const next = k + 1 < n ? angles[k + 1] : angles[0] + 2 * Math.PI;
        expect(next - a).toBeCloseTo((2 * Math.PI) / n, 6);
      });
      fx.update(100, cam);
      const r100 = b.map(flat);
      const size100 = b.map((m) => m.scale.x);
      fx.update(250, cam);
      b.forEach((m, k) => {
        expect(flat(m)).toBeGreaterThan(r100[k]);
        expect(m.scale.x).toBeLessThan(size100[k]);
        expect(m.position.y).toBeLessThan(feet.y + 0.15); // stays low
      });
      fx.update(DUST_MS, cam);
      expect(balls(fx)).toHaveLength(0);
    }
  });

  test("W7: impact smoke stays put, in smoke colour, and pops at 250 ms; the pool never grows", () => {
    const fx = effects();
    const fresh = descendants(fx.group);
    // Dust first, so the smoke reuses no stale colour.
    fx.footstep([0, 0, 0], [1, 0], 0);
    fx.update(500, cam);
    fx.impact([2, 1, -5], [0, 0, -1], { type: "world" }, "pistol", 500);
    fx.update(500, cam);
    const smoke = balls(fx);
    const at = smoke.map((m) => m.position.clone());
    for (const m of smoke) expect(colour(m)).toBe(EFFECTS.smoke);
    fx.update(700, cam);
    smoke.forEach((m, k) => expect(m.position.distanceTo(at[k])).toBe(0));
    fx.update(750, cam);
    expect(balls(fx)).toHaveLength(0);
    for (let k = 0; k < 500; k++) {
      fx.footstep([0, 0, 0], [1, 0], 1000 + k);
      fx.landing([0, 0, 0], 9, 1000 + k);
      fx.update(1000 + k, cam);
    }
    expect(descendants(fx.group)).toBe(fresh);
  });
});

describe("delayed impacts and shot marks (plan bullet-effects D3, D6, N2)", () => {
  const visibleNamed = (fx: Effects, name: string) => {
    const out: THREE.Object3D[] = [];
    fx.group.traverse((o) => o.name === name && o.visible && out.push(o));
    return out;
  };
  const at: Vec3 = [2, 1, -5];
  const dir: Vec3 = [1, 0, 0];
  const wall = { kind: "box" as const, normal: [-1, 0, 0] as Vec3 };
  const cam = cameraAt([0, 2, 2]);

  test("E3: an impact waits for its tracer; then a shot mark lies flush on the surface, 5 mm off it", () => {
    const fx = effects();
    fx.impact(at, dir, { type: "world" }, "pistol", 0, { delayMs: 250, surface: wall });
    fx.update(249, cam);
    expect(visibleNamed(fx, "spark")).toHaveLength(0);
    expect(visibleNamed(fx, "mark")).toHaveLength(0);
    fx.update(251, cam);
    expect(visibleNamed(fx, "spark")).toHaveLength(6);
    const [mark] = visibleNamed(fx, "mark");
    expect(mark.position.distanceTo(new THREE.Vector3(2 - 0.005, 1, -5))).toBeLessThan(1e-9);
    const facing = new THREE.Vector3(0, 0, 1).applyQuaternion(mark.quaternion);
    expect(facing.distanceTo(new THREE.Vector3(-1, 0, 0))).toBeLessThan(1e-6);
    expect(mark.scale.x).toBeCloseTo(MARK_SIZE.pistol, 9);
  });

  test("E6: no mark without a surface or on a body; a shotgun pellet's is smaller", () => {
    const fx = effects();
    fx.impact(at, dir, { type: "world" }, "pistol", 0, { delayMs: 0, surface: null });
    fx.impact(at, dir, { type: "body", color: 0x6e2a3a }, "pistol", 0, { delayMs: 0, surface: wall });
    fx.update(1, cam);
    expect(visibleNamed(fx, "mark")).toHaveLength(0);
    fx.impact(at, dir, { type: "world" }, "shotgun", 2, { delayMs: 0, surface: wall });
    fx.update(3, cam);
    expect(visibleNamed(fx, "mark")[0].scale.x).toBeCloseTo(MARK_SIZE.shotgun, 9);
    expect(MARK_SIZE.shotgun).toBeLessThan(MARK_SIZE.pistol);
  });

  test("E6: a mark holds 5 s, fades out by 6 s; the 65th reuses the oldest; clear() hides all", () => {
    const fx = effects();
    fx.impact(at, dir, { type: "world" }, "pistol", 0, { delayMs: 0, surface: wall });
    fx.update(1, cam);
    const [first] = visibleNamed(fx, "mark");
    const opacity = (m: THREE.Object3D) => ((m.children[0] as THREE.Mesh).material as THREE.Material).opacity;
    fx.update(4900, cam);
    expect(opacity(first)).toBe(1);
    fx.update(5500, cam);
    expect(opacity(first)).toBeGreaterThan(0);
    expect(opacity(first)).toBeLessThan(1);
    fx.update(6000, cam);
    expect(first.visible).toBe(false);

    const many = effects();
    for (let k = 0; k < 64; k++) many.impact(at, dir, { type: "world" }, "pistol", k, { delayMs: 0, surface: wall });
    many.update(100, cam);
    expect(visibleNamed(many, "mark")).toHaveLength(64);
    many.impact([0, 0, 0], dir, { type: "world" }, "pistol", 100, { delayMs: 0, surface: wall });
    many.update(101, cam);
    expect(visibleNamed(many, "mark")).toHaveLength(64);
    many.clear();
    expect(visibleNamed(many, "mark")).toHaveLength(0);
  });

  test("N2: a pending impact is not taken back by the pool before older ones", () => {
    const fx = effects();
    fx.impact(at, dir, { type: "world" }, "pistol", 0, { delayMs: 300, surface: wall }); // pending until 300
    for (let k = 0; k < 63; k++) fx.impact(at, dir, { type: "world" }, "pistol", 1 + k, { delayMs: 0, surface: wall });
    fx.impact(at, dir, { type: "world" }, "pistol", 100, { delayMs: 0, surface: wall }); // 65th: takes the oldest shown one
    fx.update(301, cam);
    expect(visibleNamed(fx, "mark")).toHaveLength(64); // the pending one still came
  });
});

describe("chips and dirt (plan bullet-effects D7, N4)", () => {
  const visibleNamed = (fx: Effects, name: string) => {
    const out: THREE.Object3D[] = [];
    fx.group.traverse((o) => o.name === name && o.visible && out.push(o));
    return out;
  };
  const cam = cameraAt([0, 2, 2]);

  test("E3: a wall hit throws 3–5 stone chips off the surface, falling, plus sparks and smoke", () => {
    const fx = effects();
    fx.impact([2, 1, -5], [1, 0, 0], { type: "world" }, "pistol", 0, { delayMs: 0, surface: { kind: "box", normal: [-1, 0, 0] } });
    fx.update(0, cam);
    const chips = visibleNamed(fx, "chip");
    expect(chips.length).toBeGreaterThanOrEqual(3);
    expect(chips.length).toBeLessThanOrEqual(5);
    expect(visibleNamed(fx, "puff").length).toBeGreaterThan(0);
    const y0 = chips.map((c) => c.position.y);
    fx.update(200, cam);
    for (const c of chips) expect(c.position.x).toBeLessThan(2); // off the wall, back towards the shooter
    fx.update(400, cam);
    chips.forEach((c, k) => expect(c.position.y).toBeLessThan(y0[k] + 1)); // gravity brings them down
    fx.update(501, cam);
    expect(visibleNamed(fx, "chip")).toHaveLength(0);
  });

  test("E4: a floor hit kicks up dirt, no chips and no smoke", () => {
    const fx = effects();
    fx.impact([0, 0, -5], [0, -0.5, -0.8], { type: "world" }, "pistol", 0, { delayMs: 0, surface: { kind: "floor", normal: [0, 1, 0] } });
    fx.update(0, cam);
    expect(visibleNamed(fx, "chip")).toHaveLength(0);
    const puffs = visibleNamed(fx, "puff");
    expect(puffs).toHaveLength(1);
    expect(((puffs[0] as THREE.Mesh).material as THREE.MeshToonMaterial).color.getHex()).toBe(EFFECTS.dirt);
    expect(visibleNamed(fx, "spark").length).toBeGreaterThan(0);
  });
});

describe("casings (plan bullet-effects D9)", () => {
  const visibleNamed = (fx: Effects, name: string) => {
    const out: THREE.Object3D[] = [];
    fx.group.traverse((o) => o.name === name && o.visible && out.push(o));
    return out;
  };
  const cam = cameraAt([0, 2, 2]);

  test("E7: a casing follows its path, fades over its last 300 ms, and is gone at 1.5 s", () => {
    const fx = effects();
    const c = fx.casing([0, 1.5, 0], [2, 1.5, 0], 0);
    fx.update(100, cam);
    expect(c.visible).toBe(true);
    expect(c.position.x).toBeCloseTo(0.2, 6);
    const opacity = () => ((c.children[1] as THREE.Mesh).material as THREE.Material).opacity;
    fx.update(1100, cam);
    expect(opacity()).toBe(1);
    fx.update(1350, cam);
    expect(opacity()).toBeLessThan(1);
    fx.update(1500, cam);
    expect(c.visible).toBe(false);
  });

  test("E7: at most 16 at once, the oldest reused; clear() hides them", () => {
    const fx = effects();
    for (let k = 0; k < 17; k++) fx.casing([0, 1.5, 0], [2, 1.5, 0], k);
    fx.update(20, cam);
    expect(visibleNamed(fx, "casing")).toHaveLength(16);
    fx.clear();
    expect(visibleNamed(fx, "casing")).toHaveLength(0);
  });
});
