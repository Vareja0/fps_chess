// Mirror of `shared/src/movement.rs` (ADR-0002, ADR-0007): the same motion
// state step, so client prediction agrees with the server. JS computes in
// doubles where the server uses f32; reconciliation absorbs the difference.
// Plans: docs/plans/movement-feel.md, docs/plans/arena.md.
import type { AbilityWire, Aabb, InputFrame, PieceKind, Ramp, Vec3 } from "../net/protocol";
import { ticks } from "../net/protocol";
import { rampSurface } from "./arena";

export const MAX_SPEED = 8;
export const GROUND_ACCEL = 60;
export const GROUND_FRICTION = 50;
export const AIR_ACCEL = 15;
export const JUMP_SPEED = 6.5;
export const GRAVITY = 20;
/** A duelist's collision body (mirror of `shared/src/arena.rs`). */
export const BODY_HALF = 0.4;
export const BODY_HEIGHT = 1.8;

/** The most a ramp lifts a body in one move, and how far below the feet a walking body snaps down (ramps D4). */
export const STEP_UP = 0.35;
/** Overlaps thinner than this (ramp footprints, boxes on any axis) are touching, not overlapping. */
const OVERLAP_EPS = 1e-4;

/**
 * The ramp's highest surface point under a body at `feet`: over the strict
 * overlap of the footprints, the edge nearest the high end; null when they
 * don't overlap (mirror of `ramp_height`, plan ramps D2).
 */
export function rampHeight(feet: Vec3, r: Ramp): number | null {
  const x0 = Math.max(feet[0] - BODY_HALF, r.min[0]);
  const x1 = Math.min(feet[0] + BODY_HALF, r.max[0]);
  const z0 = Math.max(feet[2] - BODY_HALF, r.min[2]);
  const z1 = Math.min(feet[2] + BODY_HALF, r.max[2]);
  // Footprints touching (a body pushed flush against a side) don't overlap, even with rounding.
  if (x1 - x0 <= OVERLAP_EPS || z1 - z0 <= OVERLAP_EPS) return null;
  const x = r.rise === "pos_x" ? x1 : x0;
  const z = r.rise === "pos_z" ? z1 : z0;
  return rampSurface(r, x, z);
}

/** The ramp height when a body at `feet` is inside the ramp, else null. */
function inRamp(feet: Vec3, r: Ramp): number | null {
  const h = rampHeight(feet, r);
  return h !== null && feet[1] < h && feet[1] + BODY_HEIGHT > r.min[1] ? h : null;
}

/** A piece's movement trait in duels (glossary: Trait; plan traits D3). */
export type Trait = "charge" | "double_jump" | "diagonal_dash" | "sprint" | "dash" | "blink";

const TRAIT_OF: Record<PieceKind, Trait> = {
  pawn: "charge",
  knight: "double_jump",
  bishop: "diagonal_dash",
  rook: "sprint",
  queen: "dash",
  king: "blink",
};

/** The trait a duelist playing `kind` has (mirror of `trait_for`). */
export function traitFor(kind: PieceKind): Trait {
  return TRAIT_OF[kind];
}

export const CHARGE_SPEED = 14;
export const CHARGE_TICKS = ticks(500);
export const CHARGE_COOLDOWN = ticks(5000);
export const DASH_SPEED = 20;
export const DASH_TICKS = ticks(200);
export const DASH_COOLDOWN = ticks(3000);
export const SPRINT_SPEED = 13;
export const SPRINT_TURN = Math.PI / 2;
export const BLINK_DISTANCE = 4;
export const BLINK_COOLDOWN = ticks(10_000);
export const BLINK_STEP = 0.1;

/** Frames after a start before the trait may start again (0: none); mirror of `trait_cooldown`. */
export function traitCooldown(t: Trait): number {
  switch (t) {
    case "charge":
      return CHARGE_COOLDOWN;
    case "diagonal_dash":
    case "dash":
      return DASH_COOLDOWN;
    case "blink":
      return BLINK_COOLDOWN;
    default:
      return 0;
  }
}

/** A trait's state inside the motion state (mirror of `AbilityState`), counted in input frames. */
export interface AbilityState {
  cooldown: number;
  active: number;
  /** The running dash's horizontal unit direction (x, z). */
  dir: [number, number];
  airJumpUsed: boolean;
  held: boolean;
}

/** The trait ready, nothing running. */
export function readyAbility(): AbilityState {
  return { cooldown: 0, active: 0, dir: [0, 0], airJumpUsed: false, held: false };
}

/** The wire's ability state as the client's. */
export function abilityFromWire(w: AbilityWire): AbilityState {
  return { cooldown: w.cooldown, active: w.active, dir: [w.dir[0], w.dir[1]], airJumpUsed: w.air_jump_used, held: w.held };
}

/** A duelist's motion state (glossary: Motion state). */
export interface MotionState {
  /** Feet position. */
  pos: Vec3;
  vel: Vec3;
  onGround: boolean;
  ability: AbilityState;
}

/** An independent copy of a motion state. */
export function cloneState(s: MotionState): MotionState {
  return { pos: [...s.pos], vel: [...s.vel], onGround: s.onGround, ability: { ...s.ability, dir: [...s.ability.dir] } };
}

/** Standing still on the ground at `pos`, trait ready. */
export function atRest(pos: Vec3): MotionState {
  return { pos: [...pos], vel: [0, 0, 0], onGround: true, ability: readyAbility() };
}

const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, v));

/**
 * Does a duelist standing at `feet` overlap `b`? Touching faces don't count, nor overlaps thinner than
 * `OVERLAP_EPS` on any axis: replaying from the server's f32 flush position must stay touching, not
 * inside (plan wall-flicker D1).
 */
function overlaps(feet: Vec3, b: Aabb): boolean {
  return (
    feet[0] - BODY_HALF < b.max[0] - OVERLAP_EPS &&
    feet[0] + BODY_HALF > b.min[0] + OVERLAP_EPS &&
    feet[2] - BODY_HALF < b.max[2] - OVERLAP_EPS &&
    feet[2] + BODY_HALF > b.min[2] + OVERLAP_EPS &&
    feet[1] < b.max[1] - OVERLAP_EPS &&
    feet[1] + BODY_HEIGHT > b.min[1] + OVERLAP_EPS
  );
}

/** `from` turned towards `to` (`atan2(z, x)` headings) by at most `max`; a reversal turns the positive way. */
function turnTowards(from: number, to: number, max: number): number {
  const TAU = 2 * Math.PI;
  let delta = (((to - from) % TAU) + TAU) % TAU;
  if (delta > Math.PI) delta -= TAU;
  return from + clamp(delta, -max, max);
}

/**
 * Where a blink from `from` along the unit horizontal `dir` ends: swept in
 * `BLINK_STEP` increments up to `BLINK_DISTANCE`, the last position whose
 * body overlaps no box (plan traits D6); on a ramp it follows the surface
 * up, off one it keeps its height (plan ramps D6).
 */
function blink(from: Vec3, dir: [number, number], boxes: readonly Aabb[], ramps: readonly Ramp[]): Vec3 {
  const steps = Math.round(BLINK_DISTANCE / BLINK_STEP);
  let last: Vec3 = [...from];
  for (let i = 1; i <= steps; i++) {
    const d = i * BLINK_STEP;
    const p: Vec3 = [from[0] + dir[0] * d, last[1], from[2] + dir[1] * d];
    // On a ramp: follow the surface up while each sample rises at most STEP_UP (ramps D6).
    const heights = ramps.map((r) => inRamp(p, r)).filter((h): h is number => h !== null);
    if (heights.length > 0) {
      const h = Math.max(...heights);
      if (h - p[1] > STEP_UP) break;
      p[1] = h;
    }
    if (boxes.some((b) => overlaps(p, b))) break;
    last = p;
  }
  return last;
}

/**
 * The bishop's dash direction: of the four diagonals at 45° to `facing`, the
 * one nearest the wish; ties forward first, then left; no input: forward-left.
 */
function nearestDiagonal(facing: [number, number], wish: [number, number], wishing: boolean): [number, number] {
  const r = Math.SQRT1_2;
  const [fx, fz] = facing;
  const [rx, rz] = [-fz, fx]; // right of the facing
  const diagonals: [number, number][] = [
    [(fx - rx) * r, (fz - rz) * r], // forward-left
    [(fx + rx) * r, (fz + rz) * r], // forward-right
    [(-fx - rx) * r, (-fz - rz) * r], // back-left
    [(-fx + rx) * r, (-fz + rz) * r], // back-right
  ];
  if (!wishing) return diagonals[0];
  let best = diagonals[0];
  let bestDot = -Infinity;
  for (const d of diagonals) {
    const dot = d[0] * wish[0] + d[1] * wish[1];
    if (dot > bestDot + 1e-6) {
      best = d;
      bestDot = dot;
    }
  }
  return best;
}

/**
 * Advance `state` by one input frame over `dt` seconds, colliding with
 * `boxes` and the floor, with the duelist's trait (`null`: none).
 */
export function step(
  state: MotionState,
  input: InputFrame,
  dt: number,
  boxes: readonly Aabb[],
  trait: Trait | null = null,
  ramps: readonly Ramp[] = [],
): MotionState {
  const ability: AbilityState = { ...state.ability, dir: [...state.ability.dir] };
  let [vx, vy, vz] = state.vel;
  const onGround = state.onGround;

  // (0) The trait key's press edge, and the cooldown counting down.
  const edge = input.ability && !ability.held;
  ability.held = input.ability;
  ability.cooldown = Math.max(0, ability.cooldown - 1);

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

  // (T) A press starts the trait when its cooldown allows (plan traits D5, D6).
  let start: Vec3 = [...state.pos];
  if (trait !== null && edge && ability.cooldown === 0) {
    const facing: [number, number] = [-sin, -cos];
    const l = Math.hypot(wx, wz);
    const wishOrFacing: [number, number] = wishing ? [wx / l, wz / l] : facing;
    let dash: { dir: [number, number]; ticks: number } | null = null;
    if (trait === "dash") dash = { dir: wishOrFacing, ticks: DASH_TICKS };
    if (trait === "diagonal_dash") dash = { dir: nearestDiagonal(facing, [wx, wz], wishing), ticks: DASH_TICKS };
    if (trait === "charge") dash = { dir: facing, ticks: CHARGE_TICKS };
    if (trait === "blink") start = blink(start, wishOrFacing, boxes, ramps);
    if (dash) {
      ability.dir = dash.dir;
      ability.active = dash.ticks;
    }
    // Sprint and the double jump have none (0), so this only ever starts one.
    ability.cooldown = traitCooldown(trait);
  }

  // (2) Horizontal velocity: a running dash or charge overrides the input.
  const dashing = ability.active > 0;
  if (dashing) {
    const speed = trait === "charge" ? CHARGE_SPEED : DASH_SPEED;
    vx = ability.dir[0] * speed;
    vz = ability.dir[1] * speed;
    ability.active -= 1;
  } else if (trait === "sprint" && input.ability && onGround && mz > 0) {
    // The rook's sprint: faster, and its heading turns slowly (D8).
    const speed = Math.hypot(vx, vz);
    const wishHeading = Math.atan2(wz, wx);
    const heading = speed >= 1 ? turnTowards(Math.atan2(vz, vx), wishHeading, SPRINT_TURN * dt) : wishHeading;
    const dx = Math.cos(heading) * SPRINT_SPEED - vx;
    const dz = Math.sin(heading) * SPRINT_SPEED - vz;
    const gap = Math.hypot(dx, dz);
    const maxStep = GROUND_ACCEL * dt;
    if (gap <= maxStep) {
      vx += dx;
      vz += dz;
    } else {
      vx += (dx / gap) * maxStep;
      vz += (dz / gap) * maxStep;
    }
  } else if (onGround && !wishing) {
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
  } else if (input.jump && trait === "double_jump" && !ability.airJumpUsed) {
    // The knight's one jump in the air (plan traits D9).
    vy = JUMP_SPEED;
    ability.airJumpUsed = true;
  }
  // (4) Gravity, always: walking off cover falls.
  vy -= GRAVITY * dt;

  // (5) Move one axis at a time (x, z, then y), pushing the body out of every
  // box it ends up in, back to the side it came from.
  const pos: Vec3 = start;
  const vel: Vec3 = [vx, vy, vz];
  let landed = false;
  for (const axis of [0, 2, 1]) {
    pos[axis] += vel[axis] * dt;
    if (axis === 1 && pos[1] < 0) {
      pos[1] = 0;
      vel[1] = 0;
      landed = true;
    }
    // Ramps first, so a body reaching a ramp's top is level with the platform it leads to (D4).
    for (const r of ramps) {
      const h = inRamp(pos, r);
      if (h === null) continue;
      if (axis === 1) {
        if (vel[1] <= 0) {
          pos[1] = h;
          vel[1] = 0;
          landed = true;
        }
      } else if (h - pos[1] <= STEP_UP) {
        // Walking up: lifted, and on the ground unless rising.
        pos[1] = h;
        if (vel[1] <= 0) {
          vel[1] = 0;
          landed = true;
        }
      } else if (vel[axis] !== 0) {
        // Its high end or a high side: a wall (only pushed back against the way the body moved on this axis).
        pos[axis] = vel[axis] > 0 ? r.min[axis] - BODY_HALF : r.max[axis] + BODY_HALF;
        vel[axis] = 0;
      }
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
        // Back the way it moved; at rest on this axis, out of the nearer face (plan wall-flicker D2).
        const toMin = vel[axis] > 0 || (vel[axis] === 0 && pos[axis] < (b.min[axis] + b.max[axis]) / 2);
        pos[axis] = toMin ? b.min[axis] - BODY_HALF : b.max[axis] + BODY_HALF;
      }
      vel[axis] = 0;
    }
  }
  // Walking down a ramp: snap onto it (or the floor) rather than launch off (D4).
  if (onGround && !input.jump && !landed && vel[1] <= 0) {
    let best: number | null = null;
    for (const h of [...ramps.map((r) => rampHeight(pos, r)), 0]) {
      if (h !== null && h <= pos[1] && h >= pos[1] - STEP_UP && (best === null || h > best)) best = h;
    }
    if (best !== null) {
      pos[1] = best;
      vel[1] = 0;
      landed = true;
    }
  }
  // A dash slides along walls and ends only when fully blocked (D5).
  if (dashing && Math.hypot(vel[0], vel[2]) < 1e-3) ability.active = 0;
  if (landed) ability.airJumpUsed = false;
  return { pos, vel, onGround: landed, ability };
}

/** A frame that moves nothing and asks for nothing, sent while the pointer is unlocked (plan D11). */
export function neutralFrame(seq: number, yaw: number, pitch: number): InputFrame {
  return { seq, move_x: 0, move_z: 0, yaw, pitch, fire: false, reload: false, jump: false, ability: false, view_tick: 0 };
}

/**
 * What this tick sends (plan D11): every tick of a running duel sends a
 * frame so physics never stalls; the pointer lock only picks real vs neutral.
 */
export function frameFor(s: {
  inDuel: boolean;
  open: boolean;
  paused: boolean;
  locked: boolean;
  /** The duel countdown runs: aim only (plan duel-countdown D7). */
  countingDown: boolean;
}): "real" | "neutral" | "none" {
  if (!s.inDuel || !s.open || s.paused) return "none";
  return s.locked && !s.countingDown ? "real" : "neutral";
}
