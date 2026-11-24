// Mirror of the server's aim maths (`server/src/game/duel/combat.rs`:
// `aim_dir`, `EYE_HEIGHT`) and body height (`shared::arena::BODY_HEIGHT`,
// the top of every `shared::hitbox`). Change both together — except
// `cameraSpaceToWorld`, which is client-only cosmetic camera maths (plan
// muzzle D3) with no server counterpart. Pure.
import type { Vec3 } from "../net/protocol";

/** Eye above the feet; shots start here. */
export const EYE_HEIGHT = 1.7;

/** Every duelist's hitbox height; duel bodies are drawn this tall (the hitbox's shape follows the piece). */
export const HITBOX_HEIGHT = 1.8;

/** Unit look direction: yaw 0 looks down -z, positive pitch looks up. */
export function aimDir(yaw: number, pitch: number): Vec3 {
  return [-Math.sin(yaw) * Math.cos(pitch), Math.sin(pitch), -Math.cos(yaw) * Math.cos(pitch)];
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

// ---- the shotgun's pellet pattern (plan bullet-effects D4) ----
// Mirrors the shotgun branch of `spread()` in server/src/game/duel/combat.rs
// and the shotgun's `pellets`/`spread_deg` in shared/src/weapons.rs, by hand;
// guarded by the fixture shared/weapons/shotgun_pattern.json.

/** Pellets per shotgun trigger pull. */
export const SHOTGUN_PELLETS = 8;
/** The ring pellets' angle off the aim, degrees. */
export const SHOTGUN_SPREAD_DEG = 6;

/** The shotgun's pellet directions for an aim: the centre pellet, then a ring at the spread angle starting at "up", turning towards "right". */
export function shotgunPattern(yaw: number, pitch: number): Vec3[] {
  const f = aimDir(yaw, pitch);
  const up = aimDir(yaw, pitch + Math.PI / 2);
  const right: Vec3 = [f[1] * up[2] - f[2] * up[1], f[2] * up[0] - f[0] * up[2], f[0] * up[1] - f[1] * up[0]];
  const half = (SHOTGUN_SPREAD_DEG * Math.PI) / 180;
  const [st, ct] = [Math.sin(half), Math.cos(half)];
  const ring = SHOTGUN_PELLETS - 1;
  const dirs: Vec3[] = [f];
  for (let k = 0; k < ring; k++) {
    const phi = (k * 2 * Math.PI) / ring;
    const [sp, cp] = [Math.sin(phi), Math.cos(phi)];
    dirs.push([0, 1, 2].map((i) => f[i] * ct + (up[i] * cp + right[i] * sp) * st) as Vec3);
  }
  return dirs;
}
