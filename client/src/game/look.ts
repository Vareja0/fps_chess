// Mouse-look maths for the FPS controls (plan interface D5). Pure so the
// signs and clamp are unit-tested; `Controls` composes `lookDelta` +
// `clampPitch` on every pointer move.

/** Radians per pixel of mouse movement at sensitivity 1. */
export const LOOK_RAD_PER_PX = 0.0025;

/** Straight up or down, kept a hair inside to avoid gimbal flip. */
const MAX_PITCH = Math.PI / 2 - 0.01;

export interface LookDelta {
  dyaw: number;
  dpitch: number;
}

/** Mouse movement to look rotation; yaw turns left (negative) going right. */
export function lookDelta(sensitivity: number, invertY: boolean, movementX: number, movementY: number): LookDelta {
  const rate = LOOK_RAD_PER_PX * sensitivity;
  // `+ 0` turns -0 into 0.
  return { dyaw: -movementX * rate + 0, dpitch: (invertY ? movementY : -movementY) * rate + 0 };
}

export function clampPitch(pitch: number): number {
  return Math.max(-MAX_PITCH, Math.min(MAX_PITCH, pitch));
}
