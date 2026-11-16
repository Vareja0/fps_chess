// First-person gun models (#25): which file each weapon uses, the toon
// colour rule for their materials, and fitting them to the first-person
// view. The models (assets-src/, credits in assets-src/CREDITS.md) all
// stand upright with the muzzle along +x once their node transforms apply.
import * as THREE from "three";
import type { Vec3, WeaponKind } from "../net/protocol";
import { weaponModelColor, weaponModelSize } from "./meshes";
import { toonMaterial } from "./toon";

/** Shipped model per weapon (under the model base URL); null = keep the placeholder box. */
export const GUN_MODEL: Record<WeaponKind, string | null> = {
  pistol: "guns/pistol.glb",
  shotgun: "guns/shotgun.glb",
  smg: null, // model missing (#24)
  assault_rifle: "guns/assault_rifle.glb",
  heavy: "guns/heavy.glb",
};

/** Gun models are drawn this much longer than the weapon's placeholder box (tuning). */
export const GUN_SCALE = 1.3;

const METAL = 0x2e3036;
const WOOD = 0x8a5a3c;

/**
 * Toon colour for a gun material from its base colour (linear RGB): near
 * black reads as metal, brown as wood, anything else (the models' default
 * white or grey) as the weapon's own body colour.
 */
export function gunMaterialColor([r, g, b]: [number, number, number], kind: WeaponKind): number {
  const luminance = 0.2126 * r + 0.7152 * g + 0.0722 * b;
  if (luminance < 0.1) return METAL;
  if (luminance < 0.5 && r - b > 0.05) return WOOD;
  return weaponModelColor(kind);
}

/**
 * The gun turned to point down -z (camera forward), scaled to the weapon's
 * box length × `GUN_SCALE`, and centred on the origin, in a holder (the
 * model's own transforms are kept).
 */
export function fitGun(gun: THREE.Object3D, kind: WeaponKind): THREE.Object3D {
  const turned = new THREE.Group().add(gun);
  turned.rotation.y = Math.PI / 2; // +x (muzzle) -> -z
  const holder = new THREE.Group().add(turned);
  holder.updateMatrixWorld(true);
  const box = new THREE.Box3().setFromObject(holder, true);
  const length = box.max.z - box.min.z;
  const s = (weaponModelSize(kind)[2] * GUN_SCALE) / Math.max(1e-6, length);
  turned.scale.setScalar(s);
  turned.position.copy(box.getCenter(new THREE.Vector3()).multiplyScalar(-s));
  return holder;
}

/** Give every mesh of a loaded gun its toon colour (shared, outlined materials). */
export function toonifyGun(gun: THREE.Object3D, kind: WeaponKind): THREE.Object3D {
  gun.traverse((node) => {
    if (!(node instanceof THREE.Mesh)) return;
    const original = node.material as THREE.MeshStandardMaterial;
    const c = original.color ?? new THREE.Color(1, 1, 1);
    node.material = toonMaterial(gunMaterialColor([c.r, c.g, c.b], kind));
  });
  return gun;
}

/**
 * The muzzle (plan muzzle D1): the front face center of the weapon's
 * bounding box — `(center.x, center.y, min.z)` — in the object's own space.
 * Pass a DETACHED object (before `weapon.add`): once parented under the
 * camera, `setFromObject` returns world coordinates. Works for a fitted
 * model and the placeholder box alike.
 */
export function gunMuzzle(obj: THREE.Object3D): Vec3 {
  obj.updateMatrixWorld(true);
  const box = new THREE.Box3().setFromObject(obj, true); // precise, like fitGun
  const center = box.getCenter(new THREE.Vector3());
  return [center.x, center.y, box.min.z];
}
