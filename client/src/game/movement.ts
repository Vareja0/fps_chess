// Mirror of `shared/src/movement.rs` (ADR-0002, ADR-0007): the same motion
// state step, so client prediction agrees with the server. JS computes in
// doubles where the server uses f32; reconciliation absorbs the difference.
// Plans: docs/plans/movement-feel.md, docs/plans/arena.md.
import type { Aabb, InputFrame, Vec3 } from "../net/protocol";

export const MAX_SPEED = 8;
export const GROUND_ACCEL = 60;
export const GROUND_FRICTION = 50;
export const AIR_ACCEL = 15;
export const JUMP_SPEED = 6.5;
export const GRAVITY = 20;
/** A duelist's collision body (mirror of `shared/src/arena.rs`). */
export const BODY_HALF = 0.4;
export const BODY_HEIGHT = 1.8;

/** A duelist's motion state (glossary: Motion state). */
export interface MotionState {
  /** Feet position. */
  pos: Vec3;
  vel: Vec3;
  onGround: boolean;
}

/** An independent copy of a motion state. */
export function cloneState(s: MotionState): MotionState {
  return { pos: [...s.pos], vel: [...s.vel], onGround: s.onGround };
}

/** Standing still on the ground at `pos`. */
export function atRest(pos: Vec3): MotionState {
  return { pos: [...pos], vel: [0, 0, 0], onGround: true };
}

const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, v));

/** Does a duelist standing at `feet` overlap `b` (touching faces don't count)? */
function overlaps(feet: Vec3, b: Aabb): boolean {
  return (
    feet[0] - BODY_HALF < b.max[0] &&
    feet[0] + BODY_HALF > b.min[0] &&
    feet[2] - BODY_HALF < b.max[2] &&
    feet[2] + BODY_HALF > b.min[2] &&
    feet[1] < b.max[1] &&
    feet[1] + BODY_HEIGHT > b.min[1]
  );
}

/** Advance `state` by one input frame over `dt` seconds, colliding with `boxes` and the floor. */
export function step(state: MotionState, input: InputFrame, dt: number, boxes: readonly Aabb[]): MotionState {
  let [vx, vy, vz] = state.vel;
  const onGround = state.onGround;

  // (1) Wish direction, length <= 1.
  const sin = Math.sin(input.yaw);
  const cos = Math.cos(input.yaw);
  const mx = clamp(input.move_x, -1, 1);
  const mz = clamp(input.move_z, -1, 1);
  let wx = cos * mx - sin * mz;
  let wz = -sin * mx - cos * mz;
  const len = Math.hypot(wx, wz);
  if (len > 1) {
    wx /= len;
    wz /= len;
  }
  const wishing = len >= 1e-6;

  // (2) Horizontal velocity.
  if (onGround && !wishing) {
    const speed = Math.hypot(vx, vz);
    const slowed = Math.max(0, speed - GROUND_FRICTION * dt);
    if (speed > 0) {
      vx *= slowed / speed;
      vz *= slowed / speed;
    }
  } else if (wishing) {
    const maxStep = (onGround ? GROUND_ACCEL : AIR_ACCEL) * dt;
    const dx = wx * MAX_SPEED - vx;
    const dz = wz * MAX_SPEED - vz;
    const gap = Math.hypot(dx, dz);
    if (gap <= maxStep) {
      vx += dx;
      vz += dz;
    } else {
      vx += (dx / gap) * maxStep;
      vz += (dz / gap) * maxStep;
    }
  }

  // (3) Jump, decided by the ground state at the start of the tick.
  if (input.jump && onGround) vy = JUMP_SPEED;
  // (4) Gravity, always: walking off cover falls.
  vy -= GRAVITY * dt;

  // (5) Move one axis at a time (x, z, then y), pushing the body out of every
  // box it ends up in, back to the side it came from.
  const pos: Vec3 = [...state.pos];
  const vel: Vec3 = [vx, vy, vz];
  let landed = false;
  for (const axis of [0, 2, 1]) {
    pos[axis] += vel[axis] * dt;
    if (axis === 1 && pos[1] < 0) {
      pos[1] = 0;
      vel[1] = 0;
      landed = true;
    }
    for (const b of boxes) {
      if (!overlaps(pos, b)) continue;
      if (axis === 1) {
        if (vel[1] <= 0) {
          pos[1] = b.max[1];
          landed = true;
        } else {
          pos[1] = b.min[1] - BODY_HEIGHT;
        }
      } else {
        pos[axis] = vel[axis] > 0 ? b.min[axis] - BODY_HALF : b.max[axis] + BODY_HALF;
      }
      vel[axis] = 0;
    }
  }
  return { pos, vel, onGround: landed };
}

/** A frame that moves nothing and asks for nothing, sent while the pointer is unlocked (plan D11). */
export function neutralFrame(seq: number, yaw: number, pitch: number): InputFrame {
  return { seq, move_x: 0, move_z: 0, yaw, pitch, fire: false, reload: false, jump: false, view_tick: 0 };
}

/**
 * What this tick sends (plan D11): every tick of a running duel sends a
 * frame so physics never stalls; the pointer lock only picks real vs neutral.
 */
export function frameFor(s: { inDuel: boolean; open: boolean; paused: boolean; locked: boolean }): "real" | "neutral" | "none" {
  if (!s.inDuel || !s.open || s.paused) return "none";
  return s.locked ? "real" : "neutral";
}
