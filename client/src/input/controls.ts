// Pointer-lock mouse look + WASD. Produces one InputFrame per tick.
import type { InputFrame } from "../net/protocol";
import { Latch } from "./latch";
import { neutralFrame } from "../game/movement";

const MOUSE_SENSITIVITY = 0.0025;
const MAX_PITCH = Math.PI / 2 - 0.01;

export class Controls {
  yaw = 0;
  pitch = 0;
  private keys = new Set<string>();
  private firing = false;
  /** R: one reload request per press. */
  private reload = new Latch();
  /** Space: one jump per press (movement-feel D3). */
  private jump = new Latch();
  private seq = 0;

  constructor(private element: HTMLElement) {
    addEventListener("keydown", (e) => {
      this.keys.add(e.code);
      if (e.code === "KeyR" && !e.repeat && this.locked) this.reload.press();
      if (e.code === "Space" && !e.repeat && this.locked) this.jump.press();
    });
    addEventListener("keyup", (e) => this.keys.delete(e.code));
    addEventListener("blur", () => {
      this.keys.clear();
      this.firing = false;
    });
    addEventListener("mousedown", (e) => e.button === 0 && this.locked && (this.firing = true));
    addEventListener("mouseup", (e) => e.button === 0 && (this.firing = false));
    // Losing the pointer lock lets go of the trigger (plan D7).
    document.addEventListener("pointerlockchange", () => {
      if (!this.locked) this.firing = false;
    });
    addEventListener("mousemove", (e) => {
      if (!this.locked) return;
      this.yaw -= e.movementX * MOUSE_SENSITIVITY;
      this.pitch = Math.max(-MAX_PITCH, Math.min(MAX_PITCH, this.pitch - e.movementY * MOUSE_SENSITIVITY));
    });
  }

  /** Forget R and Space presses not yet sent (no real frames while paused or unlocked). */
  dropPresses(): void {
    this.reload.take();
    this.jump.take();
  }

  /** The next frame in sequence, moving nothing (plan D11: unlocked in a running duel). */
  neutral(): InputFrame {
    this.dropPresses();
    return neutralFrame(++this.seq, this.yaw, this.pitch);
  }

  get locked(): boolean {
    return document.pointerLockElement === this.element;
  }

  lock(): void {
    this.element.requestPointerLock();
  }

  /** Sample current input state as the next frame in sequence. */
  sample(): InputFrame {
    const k = (c: string) => (this.keys.has(c) ? 1 : 0);
    return {
      seq: ++this.seq,
      move_x: k("KeyD") - k("KeyA"),
      move_z: k("KeyW") - k("KeyS"),
      yaw: this.yaw,
      pitch: this.pitch,
      fire: this.firing,
      reload: this.reload.take(),
      jump: this.jump.take(),
    };
  }
}
