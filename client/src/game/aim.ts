// Mirror of the server's aim maths and hitbox (`server/src/game/duel.rs`:
// `aim_dir`, `EYE_HEIGHT`, `HITBOX_HEIGHT`). Change both together. Pure.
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
