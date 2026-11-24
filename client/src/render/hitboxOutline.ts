/**
 * The debug view of a duelist's hitbox (plan tighter-hitboxes D9): each
 * segment of `shared/hitboxes.json` drawn as wireframe ellipse rings at its
 * bottom and top plus four vertical edges, in the body's frame (feet at the
 * origin, x its right, z its facing axis). Pure; the scene draws it.
 */
import type { PieceKind } from "../net/protocol";
import table from "../game/hitboxes.json";

/** One elliptical cylinder of a hitbox (mirror of `shared::hitbox::Segment`). */
export interface HitboxSegment {
  bottom: number;
  top: number;
  rx: number;
  rz: number;
}

/** Line segments per ring. */
const RING_SIDES = 32;

/** Line-segment vertex pairs (x, y, z each) outlining `segments`. */
export function hitboxOutline(segments: readonly HitboxSegment[]): Float32Array {
  const out: number[] = [];
  for (const { bottom, top, rx, rz } of segments) {
    for (const y of [bottom, top]) {
      for (let i = 0; i < RING_SIDES; i++) {
        const [a, b] = [i, i + 1].map((k) => (2 * Math.PI * k) / RING_SIDES);
        out.push(rx * Math.cos(a), y, rz * Math.sin(a), rx * Math.cos(b), y, rz * Math.sin(b));
      }
    }
    for (const [x, z] of [[rx, 0], [-rx, 0], [0, rz], [0, -rz]]) out.push(x, bottom, z, x, top, z);
  }
  return new Float32Array(out);
}

/** The hitbox of a duelist playing `kind`: the generated client copy of `shared/hitboxes.json`. */
export function hitboxFor(kind: PieceKind): readonly HitboxSegment[] {
  return (table as Record<PieceKind, HitboxSegment[]>)[kind];
}
