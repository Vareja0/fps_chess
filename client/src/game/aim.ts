// Mirror of the server's aim maths (`server/src/game/duel.rs`: `aim_dir`,
// `EYE_HEIGHT`). Change both together. Pure.
import type { Vec3 } from "../net/protocol";

/** Eye above the feet; shots start here. */
export const EYE_HEIGHT = 1.7;

/** Unit look direction: yaw 0 looks down -z, positive pitch looks up. */
export function aimDir(yaw: number, pitch: number): Vec3 {
  return [-Math.sin(yaw) * Math.cos(pitch), Math.sin(pitch), -Math.cos(yaw) * Math.cos(pitch)];
}
