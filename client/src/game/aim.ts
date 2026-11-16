// Mirror of the server's aim maths and hitbox (`server/src/game/duel.rs`:
// `aim_dir`, `EYE_HEIGHT`, `HITBOX_HEIGHT`). Change both together — except
// `cameraSpaceToWorld`, which is client-only cosmetic camera maths (plan
// muzzle D3) with no server counterpart. Pure.
import type { Vec3 } from "../net/protocol";

/** Eye above the feet; shots start here. */
export const EYE_HEIGHT = 1.7;

/** Every duelist's hitbox height; duel bodies are drawn this tall. */
export const HITBOX_HEIGHT = 1.8;

/** Unit look direction: yaw 0 looks down -z, positive pitch looks up. */
export function aimDir(yaw: number, pitch: number): Vec3 {
  return [-Math.sin(yaw) * Math.cos(pitch), Math.sin(pitch), -Math.cos(yaw) * Math.cos(pitch)];
}

/** Where own tracers start: low and right of the eye of a player at `feet`. */
export function gunSpot(feet: Vec3, yaw: number): Vec3 {
  return [feet[0] + Math.cos(yaw) * 0.3, feet[1] + EYE_HEIGHT - 0.25, feet[2] - Math.sin(yaw) * 0.3];
}

/**
 * A camera-space point (x right, y up, z back) as a world offset, rotated by
 * the camera's YXZ Euler angles — the same maths as
 * `THREE.Vector3.applyEuler(new THREE.Euler(pitch, yaw, roll, "YXZ"))`,
 * hand-rolled (plan muzzle D3).
 */
export function cameraSpaceToWorld(yaw: number, pitch: number, roll: number, point: Vec3): Vec3 {
  const [x, y, z] = point;
  // Rz(roll)
  const cr = Math.cos(roll);
  const sr = Math.sin(roll);
  const x1 = x * cr - y * sr;
  const y1 = x * sr + y * cr;
  // Rx(pitch)
  const cp = Math.cos(pitch);
  const sp = Math.sin(pitch);
  const y2 = y1 * cp - z * sp;
  const z2 = y1 * sp + z * cp;
  // Ry(yaw)
  const cy = Math.cos(yaw);
  const sy = Math.sin(yaw);
  return [x1 * cy + z2 * sy, y2, -x1 * sy + z2 * cy];
}
