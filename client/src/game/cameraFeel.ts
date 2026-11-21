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
/** Easing: each 60 Hz frame closes 20% of the gap, at any frame rate. */
export const ease = (dtMs: number) => 1 - Math.pow(0.8, dtMs / (1000 / 60));

export interface Feel {
  /** Camera height offset, metres (bob − landing dip). */
  offsetY: number;
  /** Camera roll, radians (negative = towards the right). */
  roll: number;
  /** Field of view added to the base, degrees. */
  fovDelta: number;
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

  reset(): void {
    this.phase = this.roll = this.fov = this.dip = this.dipLeftMs = this.fallSpeed = 0;
    this.wasAirborne = false;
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

    // `+ 0` turns -0 into 0.
    return { offsetY: bob - dip + 0, roll: this.roll + 0, fovDelta: this.fov + 0 };
  }
}
