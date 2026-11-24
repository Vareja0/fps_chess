// The binary hot path (plan binary-wire, ADR-0010): snapshots and input
// frames as compact little-endian binary WebSocket frames; every other
// message stays JSON. Hand mirror of `shared/src/wire.rs`; both are checked
// against the golden bytes in `shared/wire/fixtures.json`. Pure.
import type { EntityState, InputFrame, ServerMessage, ShotEvent } from "./protocol";

type Snapshot = Extract<ServerMessage, { type: "snapshot" }>;

const VERSION = 2;
const KIND_SNAPSHOT = 1;
const KIND_INPUT = 2;
const ENTITY_PLAYER = 0;

const RELOADING = 1;
const ON_GROUND = 2;
const AIR_JUMP_USED = 4;
const HELD = 8;
const ENTITY_FLAGS = RELOADING | ON_GROUND | AIR_JUMP_USED | HELD;
const FIRE = 1;
const RELOAD = 2;
const JUMP = 4;
const ABILITY = 8;

/** A received frame: JSON text, or a binary snapshot; `null` if malformed (plan D6, D7). */
export function decodeFrame(data: string | ArrayBuffer): ServerMessage | null {
  if (typeof data !== "string") return decodeSnapshot(data);
  try {
    return JSON.parse(data) as ServerMessage;
  } catch {
    return null;
  }
}

/** A binary snapshot frame, or `null` if malformed. */
export function decodeSnapshot(buf: ArrayBuffer): Snapshot | null {
  try {
    const r = new Reader(buf, KIND_SNAPSHOT);
    const tick = r.u32();
    const ack_input_seq = r.u32();
    const entities: EntityState[] = [];
    for (let n = r.u8(); n > 0; n--) {
      const id = r.u32();
      if (r.u8() !== ENTITY_PLAYER) throw new Malformed();
      const name = r.utf8(r.u8());
      const health = r.u16();
      const ammo = r.u16();
      const flags = r.flags(ENTITY_FLAGS);
      const pos = r.vec3();
      const vel = r.vec3();
      const yaw = r.f32();
      // The body pose, quantized (plan hitbox-pose D6).
      const pose = { hop: r.u8(), forward: r.i8(), right: r.i8(), squash: r.i8() };
      const cooldown = r.u16();
      const active = r.u8();
      const dir: [number, number] = [r.f32(), r.f32()];
      entities.push({
        id,
        kind: { type: "player", name, health, ammo, reloading: (flags & RELOADING) !== 0 },
        pos,
        vel,
        on_ground: (flags & ON_GROUND) !== 0,
        ability: {
          cooldown,
          active,
          dir,
          air_jump_used: (flags & AIR_JUMP_USED) !== 0,
          held: (flags & HELD) !== 0,
        },
        yaw,
        pose,
      });
    }
    const shots: ShotEvent[] = [];
    for (let n = r.u8(); n > 0; n--) {
      const shooter = r.u32();
      const hasHit = r.u8();
      if (hasHit > 1) throw new Malformed();
      const hit = r.u32();
      if (!hasHit && hit !== 0) throw new Malformed();
      shots.push({
        shooter,
        hit: hasHit ? hit : null,
        origin: r.vec3(),
        dir: r.vec3(),
        damage: r.u16(),
        length: r.f32(),
      });
    }
    r.end();
    return { type: "snapshot", tick, ack_input_seq, entities, shots };
  } catch (e) {
    if (isDecodeError(e)) return null;
    throw e;
  }
}

/** An input frame as a binary frame (27 bytes). */
export function encodeInput(f: InputFrame): ArrayBuffer {
  const w = new Writer();
  w.u8(VERSION);
  w.u8(KIND_INPUT);
  w.u32(f.seq);
  for (const v of [f.move_x, f.move_z, f.yaw, f.pitch]) w.f32(v);
  w.u8((f.fire ? FIRE : 0) | (f.reload ? RELOAD : 0) | (f.jump ? JUMP : 0) | (f.ability ? ABILITY : 0));
  w.u32(f.view_tick);
  return w.done();
}

/** A binary input frame back (tests; the server decodes inputs), or `null`. */
export function decodeInput(buf: ArrayBuffer): InputFrame | null {
  try {
    const r = new Reader(buf, KIND_INPUT);
    const seq = r.u32();
    const [move_x, move_z, yaw, pitch] = [r.f32(), r.f32(), r.f32(), r.f32()];
    const flags = r.flags(FIRE | RELOAD | JUMP | ABILITY);
    const view_tick = r.u32();
    r.end();
    return {
      seq,
      move_x,
      move_z,
      yaw,
      pitch,
      fire: (flags & FIRE) !== 0,
      reload: (flags & RELOAD) !== 0,
      jump: (flags & JUMP) !== 0,
      ability: (flags & ABILITY) !== 0,
      view_tick,
    };
  } catch (e) {
    if (isDecodeError(e)) return null;
    throw e;
  }
}

/** A snapshot as a binary frame (tests; the server encodes snapshots). Values
 * are assumed to fit the layout (the server's encoder checks, plan D4). */
export function encodeSnapshot(m: Snapshot): ArrayBuffer {
  const w = new Writer();
  w.u8(VERSION);
  w.u8(KIND_SNAPSHOT);
  w.u32(m.tick);
  w.u32(m.ack_input_seq);
  w.u8(m.entities.length);
  for (const e of m.entities) {
    const name = UTF8_OUT.encode(e.kind.name);
    w.u32(e.id);
    w.u8(ENTITY_PLAYER);
    w.u8(name.length);
    w.bytes(name);
    w.u16(e.kind.health);
    w.u16(e.kind.ammo);
    w.u8(
      (e.kind.reloading ? RELOADING : 0) |
        (e.on_ground ? ON_GROUND : 0) |
        (e.ability.air_jump_used ? AIR_JUMP_USED : 0) |
        (e.ability.held ? HELD : 0),
    );
    for (const v of [...e.pos, ...e.vel, e.yaw]) w.f32(v);
    w.u8(e.pose.hop);
    for (const v of [e.pose.forward, e.pose.right, e.pose.squash]) w.i8(v);
    w.u16(e.ability.cooldown);
    w.u8(e.ability.active);
    for (const v of e.ability.dir) w.f32(v);
  }
  w.u8(m.shots.length);
  for (const s of m.shots) {
    w.u32(s.shooter);
    w.u8(s.hit === null ? 0 : 1);
    w.u32(s.hit ?? 0);
    for (const v of [...s.origin, ...s.dir]) w.f32(v);
    w.u16(s.damage);
    w.f32(s.length);
  }
  return w.done();
}

class Malformed extends Error {}

/** Strict UTF-8 that keeps a leading byte-order mark, as Rust's `from_utf8` does. */
const UTF8 = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
const UTF8_OUT = new TextEncoder();

/** What a malformed frame throws while decoding (anything else is a bug). */
function isDecodeError(e: unknown): boolean {
  return e instanceof Malformed || e instanceof RangeError || e instanceof TypeError;
}

class Reader {
  private view: DataView;
  private at = 2;

  constructor(buf: ArrayBuffer, kind: number) {
    this.view = new DataView(buf);
    if (buf.byteLength < 2 || this.view.getUint8(0) !== VERSION || this.view.getUint8(1) !== kind) {
      throw new Malformed();
    }
  }
  private step(n: number): number {
    const at = this.at;
    if (at + n > this.view.byteLength) throw new Malformed();
    this.at += n;
    return at;
  }
  u8(): number {
    return this.view.getUint8(this.step(1));
  }
  i8(): number {
    return this.view.getInt8(this.step(1));
  }
  u16(): number {
    return this.view.getUint16(this.step(2), true);
  }
  u32(): number {
    return this.view.getUint32(this.step(4), true);
  }
  f32(): number {
    return this.view.getFloat32(this.step(4), true);
  }
  vec3(): [number, number, number] {
    return [this.f32(), this.f32(), this.f32()];
  }
  utf8(n: number): string {
    const at = this.step(n);
    return UTF8.decode(new Uint8Array(this.view.buffer, at, n));
  }
  flags(known: number): number {
    const f = this.u8();
    if ((f & ~known) !== 0) throw new Malformed();
    return f;
  }
  end(): void {
    if (this.at !== this.view.byteLength) throw new Malformed();
  }
}

class Writer {
  private out: number[] = [];
  private scratch = new DataView(new ArrayBuffer(4));

  u8(v: number): void {
    this.out.push(v & 0xff);
  }
  /** Two's complement; the caller keeps `v` in -128..127 (the server's pose is quantized, plan hitbox-pose D3). */
  i8(v: number): void {
    this.out.push(v & 0xff);
  }
  u16(v: number): void {
    this.scratch.setUint16(0, v, true);
    this.push(2);
  }
  u32(v: number): void {
    this.scratch.setUint32(0, v, true);
    this.push(4);
  }
  f32(v: number): void {
    this.scratch.setFloat32(0, v, true);
    this.push(4);
  }
  bytes(b: Uint8Array): void {
    this.out.push(...b);
  }
  private push(n: number): void {
    for (let i = 0; i < n; i++) this.out.push(this.scratch.getUint8(i));
  }
  done(): ArrayBuffer {
    return new Uint8Array(this.out).buffer;
  }
}
