// Gunfire effects in the cel-shaded cartoon look (plan gunfire-effects): a
// round, inked muzzle "bang" held for three drawings, flat tracers, and
// sparks plus smoke puffs where shots end. Every object comes from a fixed
// pool made once; nothing is created or disposed per shot (D12). Driven by
// time, not frames; randomness is injectable for tests (D13).
import * as THREE from "three";
import type { Vec3, WeaponKind } from "../net/protocol";
import { noOutline } from "./meshes";
import { EFFECTS, PALETTE } from "./palette";

/** The bang's bumps: radius `1 + BUMP · sin(n·θ + φ)` (D1). */
export const BUMP = 0.1;
/** The ink layer sits this far outside the outer layer, in bang radii (D1). */
export const INK_MARGIN = 0.15;
const SEGMENTS = 48;
const MID_SCALE = 0.75;
const CORE_SCALE = 0.45;
/** Bang radius by weapon, m (D7). */
export const FLASH_RADIUS: Record<WeaponKind, number> = {
  pistol: 0.12,
  smg: 0.1,
  assault_rifle: 0.15,
  shotgun: 0.2,
  heavy: 0.24,
};
/** Each held drawing lasts this long, ms; three drawings (D2). */
const DRAWING_MS = 30;
const DRAWING_SCALE = [1, 0.7, 0.4];
/** Muzzle light by drawing (D6). */
const LIGHT_BY_DRAWING = [6, 3, 0];
const FLASH_POOL = 4;

/** Where a flash is: a world point and direction, or a point on an object (the own gun, shooting along its −z; D5). */
export type FlashSource = { type: "world"; at: Vec3; dir: Vec3 } | { type: "attached"; obj: THREE.Object3D; local: Vec3 };

const basic = (color: number) => noOutline(new THREE.MeshBasicMaterial({ color }));
const MATERIALS = {
  ink: basic(PALETTE.outline),
  outer: basic(EFFECTS.flash),
  mid: basic(EFFECTS.flashMid),
  core: basic(EFFECTS.flashCore),
};

/** A fan of `SEGMENTS` triangles around the origin; its rim is set by `setRim`. */
function fanGeometry(): THREE.BufferGeometry {
  const g = new THREE.BufferGeometry();
  g.setAttribute("position", new THREE.BufferAttribute(new Float32Array((SEGMENTS + 1) * 3), 3));
  const index: number[] = [];
  for (let i = 0; i < SEGMENTS; i++) index.push(0, 1 + i, 1 + ((i + 1) % SEGMENTS));
  g.setIndex(index);
  return g;
}

/** Set a fan's rim to radius `r(θ)` at `z`. */
function setRim(g: THREE.BufferGeometry, r: (theta: number) => number, z: number): void {
  const pos = g.getAttribute("position") as THREE.BufferAttribute;
  pos.setXYZ(0, 0, 0, z);
  for (let i = 0; i < SEGMENTS; i++) {
    const theta = (2 * Math.PI * i) / SEGMENTS;
    pos.setXYZ(1 + i, r(theta) * Math.cos(theta), r(theta) * Math.sin(theta), z);
  }
  pos.needsUpdate = true;
  g.computeBoundingSphere();
}

/** An ellipse fan, `a` along x from its centre, `b` across (D3). */
function ellipse(a: number, b: number, z: number): THREE.BufferGeometry {
  const g = fanGeometry();
  const pos = g.getAttribute("position") as THREE.BufferAttribute;
  pos.setXYZ(0, 0, 0, z);
  for (let i = 0; i < SEGMENTS; i++) {
    const theta = (2 * Math.PI * i) / SEGMENTS;
    pos.setXYZ(1 + i, a * Math.cos(theta), b * Math.sin(theta), z);
  }
  g.computeBoundingSphere();
  return g;
}

/** Layer depths in the bang's frame, so the flat layers never fight (front: core). */
const Z = { ink: -0.003, outer: 0, mid: 0.003, core: 0.006 };

/** A flare: an ellipse of length `len` and width `wid` (bang radii) from the bang's centre at angle `angle`, inked. */
function flare(len: number, wid: number, angle: number): THREE.Object3D {
  const g = new THREE.Group();
  g.name = "flare";
  const a = len / 2;
  const b = wid / 2;
  const ink = new THREE.Mesh(ellipse(a + INK_MARGIN, b + INK_MARGIN, Z.ink), MATERIALS.ink);
  const outer = new THREE.Mesh(ellipse(a, b, Z.outer), MATERIALS.outer);
  g.add(ink, outer);
  g.rotation.z = angle;
  g.position.set(a * Math.cos(angle), a * Math.sin(angle), 0);
  return g;
}

const CORE_GEOMETRY = (() => {
  const g = fanGeometry();
  setRim(g, () => CORE_SCALE, Z.core);
  return g;
})();
/** The three flares, in a group whose x is the shot direction (D3). */
function flares(): THREE.Group {
  const g = new THREE.Group();
  g.name = "flares";
  g.add(flare(2.2, 0.6, 0), flare(1, 0.4, Math.PI / 3), flare(1, 0.4, -Math.PI / 3));
  return g;
}

interface Flash {
  root: THREE.Group;
  bang: THREE.Group;
  spin: THREE.Group;
  flares: THREE.Group;
  core: THREE.Mesh;
  geometry: { ink: THREE.BufferGeometry; outer: THREE.BufferGeometry; mid: THREE.BufferGeometry };
  source: FlashSource | null;
  radius: number;
  start: number;
  /** In-plane turn of drawing 0 and the extra turn of drawing 1, rad (D2). */
  spin0: number;
  spin1: number;
  live: boolean;
}

function makeFlash(): Flash {
  const geometry = { ink: fanGeometry(), outer: fanGeometry(), mid: fanGeometry() };
  const named = (m: THREE.Mesh, name: string) => ((m.name = name), m);
  const core = named(new THREE.Mesh(CORE_GEOMETRY, MATERIALS.core), "core");
  const spin = new THREE.Group().add(
    named(new THREE.Mesh(geometry.ink, MATERIALS.ink), "ink"),
    named(new THREE.Mesh(geometry.outer, MATERIALS.outer), "outer"),
    named(new THREE.Mesh(geometry.mid, MATERIALS.mid), "mid"),
    core,
  );
  spin.name = "spin";
  const bang = new THREE.Group().add(spin);
  bang.name = "bang";
  const fl = flares();
  const root = new THREE.Group().add(bang, fl);
  root.name = "flash";
  root.visible = false;
  return { root, bang, spin, flares: fl, core, geometry, source: null, radius: 0, start: -Infinity, spin0: 0, spin1: 0, live: false };
}

const tmp = {
  centre: new THREE.Vector3(),
  dir: new THREE.Vector3(),
  cam: new THREE.Vector3(),
  view: new THREE.Vector3(),
  x: new THREE.Vector3(),
  y: new THREE.Vector3(),
  z: new THREE.Vector3(),
  basis: new THREE.Matrix4(),
};

export class Effects {
  /** Every effect object; added to the scene once. */
  readonly group = new THREE.Group();
  /** The muzzle light, stepped with the latest flash (D6). */
  readonly light = new THREE.PointLight(EFFECTS.flash, 0, 8);
  private flashes: Flash[] = [];

  constructor(private rand: () => number = Math.random) {
    this.group.add(this.light);
    for (let i = 0; i < FLASH_POOL; i++) {
      const f = makeFlash();
      this.flashes.push(f);
      this.group.add(f.root);
    }
  }

  /** A muzzle flash from `source`, sized for `weapon`; returns its root (tests). */
  flash(source: FlashSource, weapon: WeaponKind, now: number): THREE.Object3D {
    // Free: never used, or past its last drawing at `now` even if no frame ran (D12).
    const done = (x: Flash) => !x.live || now - x.start >= DRAWING_MS * DRAWING_SCALE.length;
    const f = this.flashes.find(done) ?? this.flashes.reduce((a, b) => (b.start < a.start ? b : a));
    const n = 6 + Math.floor(this.rand() * 3);
    const phi = this.rand() * 2 * Math.PI;
    const r = (theta: number) => 1 + BUMP * Math.sin(n * theta + phi);
    setRim(f.geometry.outer, r, Z.outer);
    setRim(f.geometry.mid, (t) => MID_SCALE * r(t), Z.mid);
    setRim(f.geometry.ink, (t) => r(t) + INK_MARGIN, Z.ink);
    f.spin0 = this.rand() * 2 * Math.PI;
    f.spin1 = ((20 + this.rand() * 20) * Math.PI) / 180;
    f.source = source;
    f.radius = FLASH_RADIUS[weapon];
    f.start = now;
    f.live = true;
    f.root.visible = true;
    return f.root;
  }

  /** Step every effect to `now` and turn the flat ones to `camera`. */
  update(now: number, camera: THREE.Camera): void {
    camera.updateWorldMatrix(true, false);
    const cam = tmp.cam.setFromMatrixPosition(camera.matrixWorld);
    let latest: Flash | null = null;
    for (const f of this.flashes) {
      if (!f.live) continue;
      const drawing = Math.max(0, Math.floor((now - f.start) / DRAWING_MS));
      if (drawing >= DRAWING_SCALE.length) {
        f.live = false;
        f.root.visible = false;
        continue;
      }
      if (!latest || f.start > latest.start) latest = f;
      this.place(f, camera, cam);
      f.bang.scale.setScalar(f.radius * DRAWING_SCALE[drawing]);
      f.spin.rotation.z = f.spin0 + (drawing >= 1 ? f.spin1 : 0);
      f.core.visible = drawing < 2;
      f.flares.visible = drawing === 0;
      f.flares.scale.setScalar(f.radius);
    }
    if (latest) {
      const drawing = Math.max(0, Math.floor((now - latest.start) / DRAWING_MS));
      this.light.position.copy(latest.root.position);
      this.light.intensity = LIGHT_BY_DRAWING[drawing];
    } else {
      this.light.intensity = 0;
    }
    this.group.updateMatrixWorld(true);
  }

  /** Put a flash at its source and face it to the camera (D4, D5). */
  private place(f: Flash, camera: THREE.Camera, cam: THREE.Vector3): void {
    const src = f.source!;
    const centre = tmp.centre;
    const dir = tmp.dir;
    if (src.type === "world") {
      dir.set(...src.dir).normalize();
      centre.set(...src.at).addScaledVector(dir, f.radius);
    } else {
      src.obj.updateWorldMatrix(true, false);
      centre.set(...src.local).applyMatrix4(src.obj.matrixWorld);
      dir.set(0, 0, -1).transformDirection(src.obj.matrixWorld);
    }
    f.root.position.copy(centre);
    f.root.updateMatrixWorld(true);
    f.bang.lookAt(cam);

    // Flares: x along the shot, z the view turned square to it (axial billboard).
    const x = tmp.x.copy(dir);
    const z = tmp.z.copy(cam).sub(centre);
    z.addScaledVector(x, -x.dot(z));
    if (z.lengthSq() < 1e-6 * Math.max(1e-12, cam.distanceToSquared(centre))) {
      z.set(0, 1, 0).transformDirection(camera.matrixWorld); // on the shot line: the camera's up
      z.addScaledVector(x, -x.dot(z));
      if (z.lengthSq() < 1e-12) z.set(Math.abs(x.y) < 0.9 ? 0 : 1, Math.abs(x.y) < 0.9 ? 1 : 0, 0).addScaledVector(x, -x.y);
    }
    z.normalize();
    const y = tmp.y.crossVectors(z, x);
    f.flares.quaternion.setFromRotationMatrix(tmp.basis.makeBasis(x, y, z));
  }
}
