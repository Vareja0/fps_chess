// The opponent's footsteps and landings for their dust (plan walk-dust), from
// its drawn (interpolated) motion. Its pose output was the client-only body
// animation (plan body-animation); the drawn pose now comes from the server
// (plan hitbox-pose, ADR-0011, `shared::pose`), so the pose here is unused by
// the scene. Pure; stepped once per rendered frame.
import type { Vec3 } from "../net/protocol";
import { ease } from "./cameraFeel";
import { JUMP_SPEED, MAX_SPEED } from "./movement";

/** Hop height at full speed, m (D2). */
export const HOP_HEIGHT = 0.1;
/** Hops per second at full speed (D3). */
export const HOP_HZ = 2.5;
/** Lean at full speed, rad (D2). */
export const MAX_LEAN = (10 * Math.PI) / 180;
/** Squash on landing and stretch while rising, fraction of the height (D2). */
export const MAX_SQUASH = 0.12;
export const MAX_STRETCH = 0.12;
/** Landing squash per m/s of fall speed (D5). */
const SQUASH_PER_FALL_SPEED = 0.015;
/** A landing squash recovers linearly in this long, ms (D5). */
export const SQUASH_RECOVERY_MS = 150;
/** A landing kicks up dust only from this fall speed, m/s (plan walk-dust D1). */
export const DUST_MIN_FALL = 2;
/** Walking on the ground puffs dust every this many metres (plan walk-dust D1, playtest: a trail). */
export const DUST_STEP_M = 0.6;
/** A drawn move longer than this in one frame is a teleport (D7), m. */
const TELEPORT_M = 2;
const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

/** How the body's pose group is moved: lift, lean (rad), scale (D9). */
export interface BodyPose {
  /** Lift off the feet, m (the hop). */
  offsetY: number;
  /** Tilt of the top towards the facing, rad. */
  forward: number;
  /** Tilt of the top towards the body's right, rad. */
  right: number;
  /** Height scale (squash < 1 < stretch). */
  scaleY: number;
  /** Width scale, `1 / sqrt(scaleY)`: the volume is kept. */
  scaleXZ: number;
}

const IDENTITY: BodyPose = { offsetY: 0, forward: 0, right: 0, scaleY: 1, scaleXZ: 1 };

export class BodyFeel {
  private prev: Vec3 | null = null;
  /** The last raw per-frame velocity (horizontal, vertical), m/s. */
  private rawX = 0;
  private rawZ = 0;
  private vy = 0;
  /** The eased horizontal velocity, m/s (D6). */
  private vx = 0;
  private vz = 0;
  private phase = 0;
  private forward = 0;
  private right = 0;
  private airborne = false;
  private fallSpeed = 0;
  private squash = 0;
  private squashLeftMs = 0;
  private pose: BodyPose = { ...IDENTITY };
  /** Ground distance walked since the last puff, m. */
  private stride = 0;
  /** The last update's footstep: the unit walking direction `[x, z]` if it walked another `DUST_STEP_M` (plan walk-dust D1). */
  lastStep: [number, number] | null = null;
  /** The last update's landing fall speed, m/s, if it landed hard enough for dust (D1). */
  lastLanding: number | null = null;

  reset(): void {
    this.prev = null;
    this.rawX = this.rawZ = this.vy = this.vx = this.vz = 0;
    this.phase = this.forward = this.right = 0;
    this.airborne = false;
    this.fallSpeed = this.squash = this.squashLeftMs = 0;
    this.pose = { ...IDENTITY };
    this.stride = 0;
    this.lastStep = this.lastLanding = null;
  }

  update(pos: Vec3, yaw: number, onGround: boolean, dtMs: number): BodyPose {
    const prev = this.prev;
    this.lastStep = this.lastLanding = null;
    this.prev = [pos[0], pos[1], pos[2]];
    // The first update and a zero step only record where the body is (D6, D8).
    if (prev === null || dtMs <= 0) return { ...this.pose };
    const dt = dtMs / 1000;

    // The motion estimate; a teleport keeps the previous frame's (D7).
    const [dx, dy, dz] = [pos[0] - prev[0], pos[1] - prev[1], pos[2] - prev[2]];
    if (Math.hypot(dx, dy, dz) <= TELEPORT_M) {
      this.rawX = dx / dt;
      this.rawZ = dz / dt;
      this.vy = dy / dt;
    }
    const k = ease(dtMs);
    this.vx += (this.rawX - this.vx) * k;
    this.vz += (this.rawZ - this.vz) * k;
    const speed01 = Math.min(1, Math.hypot(this.vx, this.vz) / MAX_SPEED);

    // Lean towards the motion, along the facing and its right (D4).
    const [s, c] = [Math.sin(yaw), Math.cos(yaw)];
    const fwd = -(this.vx * s + this.vz * c);
    const side = this.vx * c - this.vz * s;
    this.forward += (clamp((MAX_LEAN * fwd) / MAX_SPEED, -MAX_LEAN, MAX_LEAN) - this.forward) * k;
    this.right += (clamp((MAX_LEAN * side) / MAX_SPEED, -MAX_LEAN, MAX_LEAN) - this.right) * k;

    // Hop on the ground; stretch rising, squash on landing (D3, D5).
    let offsetY = 0;
    let scaleY: number;
    if (!onGround) {
      this.airborne = true;
      this.fallSpeed = Math.max(0, -this.vy);
      scaleY = 1 + MAX_STRETCH * clamp(this.vy / JUMP_SPEED, 0, 1);
    } else {
      let recoverMs = dtMs;
      const landed = this.airborne;
      if (landed) {
        this.airborne = false;
        this.squash = Math.min(MAX_SQUASH, SQUASH_PER_FALL_SPEED * this.fallSpeed);
        this.squashLeftMs = SQUASH_RECOVERY_MS;
        this.phase = 0;
        recoverMs = 0; // the landing frame shows the full squash
        if (this.fallSpeed >= DUST_MIN_FALL) this.lastLanding = this.fallSpeed;
      }
      this.squashLeftMs = Math.max(0, this.squashLeftMs - recoverMs);
      scaleY = 1 - this.squash * (this.squashLeftMs / SQUASH_RECOVERY_MS);
      this.phase += Math.PI * HOP_HZ * dt * speed01;
      // Another DUST_STEP_M walked on the ground (not on the landing frame, which rings instead).
      const v = Math.hypot(this.vx, this.vz);
      this.stride += v * dt;
      if (landed) this.stride = 0;
      else if (this.stride >= DUST_STEP_M && v > 0) {
        this.stride %= DUST_STEP_M;
        this.lastStep = [this.vx / v, this.vz / v];
      }
      offsetY = HOP_HEIGHT * speed01 * Math.abs(Math.sin(this.phase));
    }

    // `+ 0` turns -0 into 0.
    this.pose = {
      offsetY: offsetY + 0,
      forward: this.forward + 0,
      right: this.right + 0,
      scaleY,
      scaleXZ: 1 / Math.sqrt(scaleY),
    };
    return { ...this.pose };
  }
}
