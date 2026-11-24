// The **Body pose** as the client draws it (plan hitbox-pose D7, ADR-0011):
// the server's quantized pose turned back into hop, lean and scale. Mirror of
// `shared::pose::Pose`'s dequantizing (`offset_y`, `forward_rad`, `right_rad`,
// `scale_y`, `scale_xz`); interpolated values may be fractional. Pure.
import type { PoseWire } from "../net/protocol";
import type { BodyPose } from "./bodyFeel";

/** Mirrors of `shared::pose`'s constants: hop height at full speed (m), lean at full speed (rad), squash/stretch. */
export const HOP_HEIGHT = 0.1;
export const MAX_LEAN = (10 * Math.PI) / 180;
export const MAX_SQUASH = 0.12;
export const MAX_STRETCH = 0.12;

/** The drawn pose of a received (possibly interpolated) quantized pose. */
export function bodyPose(p: PoseWire): BodyPose {
  const scaleY = 1 + (p.squash / 127) * MAX_SQUASH;
  // `+ 0` turns -0 into 0.
  return {
    offsetY: (p.hop / 255) * HOP_HEIGHT + 0,
    forward: (p.forward / 127) * MAX_LEAN + 0,
    right: (p.right / 127) * MAX_LEAN + 0,
    scaleY,
    scaleXZ: 1 / Math.sqrt(scaleY),
  };
}
