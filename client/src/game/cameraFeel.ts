// First-person camera feel (cosmetic, client only): head bob, landing dip,
// strafe roll and FOV kick, from the own motion state (plan:
// docs/plans/movement-feel.md, D8). Pure; stepped once per rendered frame.
import { MAX_SPEED, type MotionState } from "./movement";

const BOB_HEIGHT = 0.04; // m at full speed
const BOB_HZ = 1.8; // steps per second at full speed
const DIP_PER_FALL_SPEED = 0.008; // m per m/s of fall speed
const MAX_DIP = 0.08; // m
const DIP_RECOVERY_MS = 150;
const MAX_ROLL = (2 * Math.PI) / 180; // rad at full sideways speed
const MAX_FOV_KICK = 3; // degrees at full speed
/** The own trait firing (plan duel-board-animations D8): FOV kick, degrees, or a double jump's dip, m; and how long they ease back, ms. */
const TRAIT_FOV_KICK = 8;
const TRAIT_DIP = 0.05;
const TRAIT_MS = 250;
/** Easing: each 60 Hz frame closes 20% of the gap, at any frame rate. */
export const ease = (dtMs: number) => 1 - Math.pow(0.8, dtMs / (1000 / 60));

export interface Feel {
  /** Camera height offset, metres (bob − landing dip). */
  offsetY: number;
  /** Camera roll, radians (negative = towards the right). */
  roll: number;
  /** Field of view added to the base, degrees. */
  fovDelta: number;
  /** How far the gun is swung down and back by the own trait, 0..1. */
  swing: number;
}

export class CameraFeel {
  private phase = 0;
  private roll = 0;
  private fov = 0;
  private dip = 0;
  private dipLeftMs = 0;
  private wasAirborne = false;
  /** Fall speed of the last airborne state seen. */
  private fallSpeed = 0;
  /** The own trait's last fire: time left of its feedback, ms, and whether it was a double jump. */
  private traitLeftMs = 0;
  private traitJump = false;
  private lastCooldown = 0;
  private lastAirJump = false;

  reset(): void {
    this.phase = this.roll = this.fov = this.dip = this.dipLeftMs = this.fallSpeed = 0;
    this.wasAirborne = false;
    this.traitLeftMs = this.lastCooldown = 0;
    this.traitJump = this.lastAirJump = false;
  }

  update(state: MotionState, yaw: number, dtMs: number): Feel {
    const [vx, vy, vz] = state.vel;
    const speed = Math.min(1, Math.hypot(vx, vz) / MAX_SPEED);
    const dt = dtMs / 1000;
    let recoverMs = dtMs;

    // Head bob, on the ground only.
    let bob = 0;
    if (state.onGround) {
      this.phase += 2 * Math.PI * BOB_HZ * dt * speed;
      bob = BOB_HEIGHT * speed * Math.sin(this.phase);
    }

    // Landing dip.
    if (!state.onGround) {
      this.wasAirborne = true;
      this.fallSpeed = Math.max(0, -vy);
    } else if (this.wasAirborne) {
      this.wasAirborne = false;
      this.dip = Math.min(MAX_DIP, DIP_PER_FALL_SPEED * this.fallSpeed);
      this.dipLeftMs = DIP_RECOVERY_MS;
      recoverMs = 0; // the landing frame shows the full dip
    }
    this.dipLeftMs = Math.max(0, this.dipLeftMs - recoverMs);
    const dip = this.dip * (this.dipLeftMs / DIP_RECOVERY_MS);

    // Strafe roll and FOV kick, eased frame-rate independently.
    const sideways = (vx * Math.cos(yaw) - vz * Math.sin(yaw)) / MAX_SPEED;
    const k = ease(dtMs);
    this.roll += (-MAX_ROLL * sideways - this.roll) * k;
    this.fov += (MAX_FOV_KICK * speed - this.fov) * k;

    // The own trait fired: its cooldown started, or the air jump was spent (D8).
    const { cooldown, airJumpUsed } = state.ability;
    const fired = cooldown > this.lastCooldown;
    const jumped = airJumpUsed && !this.lastAirJump;
    this.lastCooldown = cooldown;
    this.lastAirJump = airJumpUsed;
    if (fired || jumped) {
      this.traitLeftMs = TRAIT_MS;
      this.traitJump = jumped && !fired;
    } else {
      this.traitLeftMs = Math.max(0, this.traitLeftMs - dtMs);
    }
    const w = (this.traitLeftMs / TRAIT_MS) ** 2;
    const kick = this.traitJump ? 0 : TRAIT_FOV_KICK * w;
    const traitDip = this.traitJump ? TRAIT_DIP * w : 0;

    // `+ 0` turns -0 into 0.
    return { offsetY: bob - dip - traitDip + 0, roll: this.roll + 0, fovDelta: this.fov + kick + 0, swing: w + 0 };
  }
}
