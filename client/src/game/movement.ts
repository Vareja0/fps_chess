// Mirror of `shared/src/movement.rs`. Must produce the same result as the
// server for prediction to line up.
import type { InputFrame, Vec3 } from "../net/protocol";

export const PLAYER_SPEED = 8;
/** Placeholder arena bound: players stay within ±this on x and z. */
export const ARENA_HALF_SIZE = 30;

const clamp = (v: number) => Math.max(-1, Math.min(1, v));
const bound = (v: number) => Math.max(-ARENA_HALF_SIZE, Math.min(ARENA_HALF_SIZE, v));

export function step(pos: Vec3, input: InputFrame, dt: number): Vec3 {
  const sin = Math.sin(input.yaw);
  const cos = Math.cos(input.yaw);
  const mx = clamp(input.move_x);
  const mz = clamp(input.move_z);
  let dx = cos * mx - sin * mz;
  let dz = -sin * mx - cos * mz;
  const len = Math.hypot(dx, dz);
  if (len > 1) {
    dx /= len;
    dz /= len;
  }
  return [bound(pos[0] + dx * PLAYER_SPEED * dt), pos[1], bound(pos[2] + dz * PLAYER_SPEED * dt)];
}
