// Mirror of `shared/src/movement.rs` (ADR-0002, ADR-0007): the same motion
// state step, so client prediction agrees with the server. JS computes in
// doubles where the server uses f32; reconciliation absorbs the difference.
// Plan: docs/plans/movement-feel.md.
import type { InputFrame, Vec3 } from "../net/protocol";

export const MAX_SPEED = 8;
export const GROUND_ACCEL = 60;
export const GROUND_FRICTION = 50;
export const AIR_ACCEL = 15;
export const JUMP_SPEED = 6.5;
export const GRAVITY = 20;
/** Placeholder arena bound: players stay within ±this on x and z. */
export const ARENA_HALF_SIZE = 30;

/** A duelist's motion state (glossary: Motion state). */
export interface MotionState {
  /** Feet position. */
  pos: Vec3;
  vel: Vec3;
  onGround: boolean;
}

/** Standing still on the ground at `pos`. */
export function atRest(pos: Vec3): MotionState {
  return { pos: [...pos], vel: [0, 0, 0], onGround: true };
}

const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, v));

/** Advance `state` by one input frame over `dt` seconds (plan D2). */
export function step(state: MotionState, input: InputFrame, dt: number): MotionState {
  let [vx, vy, vz] = state.vel;
  let onGround = state.onGround;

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
  if (input.jump && onGround) {
    vy = JUMP_SPEED;
    onGround = false;
  }
  // (4) Gravity.
  if (!onGround) vy -= GRAVITY * dt;
  // (5) Move.
  const pos: Vec3 = [state.pos[0] + vx * dt, state.pos[1] + vy * dt, state.pos[2] + vz * dt];
  // (6) Ground at y = 0.
  if (pos[1] <= 0 && vy <= 0) {
    pos[1] = 0;
    vy = 0;
    onGround = true;
  }
  // (7) Walls stop the velocity into them.
  if (Math.abs(pos[0]) > ARENA_HALF_SIZE) {
    pos[0] = clamp(pos[0], -ARENA_HALF_SIZE, ARENA_HALF_SIZE);
    vx = 0;
  }
  if (Math.abs(pos[2]) > ARENA_HALF_SIZE) {
    pos[2] = clamp(pos[2], -ARENA_HALF_SIZE, ARENA_HALF_SIZE);
    vz = 0;
  }
  return { pos, vel: [vx, vy, vz], onGround };
}

/** Today's instant-velocity step on position only, kept until prediction moves to `step` (plan slice 4). */
export function stepPosition(pos: Vec3, input: InputFrame, dt: number): Vec3 {
  const sin = Math.sin(input.yaw);
  const cos = Math.cos(input.yaw);
  const mx = clamp(input.move_x, -1, 1);
  const mz = clamp(input.move_z, -1, 1);
  let dx = cos * mx - sin * mz;
  let dz = -sin * mx - cos * mz;
  const len = Math.hypot(dx, dz);
  if (len > 1) {
    dx /= len;
    dz /= len;
  }
  const bound = (v: number) => clamp(v, -ARENA_HALF_SIZE, ARENA_HALF_SIZE);
  return [bound(pos[0] + dx * MAX_SPEED * dt), pos[1], bound(pos[2] + dz * MAX_SPEED * dt)];
}
