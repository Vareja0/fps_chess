// Pointer-lock mouse look + the bound keys (plan key-bindings). Produces one InputFrame per tick.
import type { InputFrame } from "../net/protocol";
import { Latch } from "./latch";
import { neutralFrame } from "../game/movement";
import { clampPitch, lookDelta } from "../game/look";
import { DEFAULT_KEYS, heldInput, pressedAction, sameKeys, type KeyBindings } from "../game/keyBindings";

export class Controls {
  yaw = 0;
  pitch = 0;
  /** Settings applied live from the menu (plan interface D5). */
  private sensitivity = 1;
  private invertY = false;
  /** The duel actions' keys (plan key-bindings D9). */
  private bindings: KeyBindings = { ...DEFAULT_KEYS };
  private keys = new Set<string>();
  private firing = false;
  /** The reload key: one reload request per press. */
  private reload = new Latch();
  /** The jump key: one jump per press (movement-feel D3). */
  private jump = new Latch();
  /** The trait key: a tap shorter than a tick still counts as one held frame (plan traits D1). */
  private ability = new Latch();
  private seq = 0;

  constructor(private element: HTMLElement) {
    addEventListener("keydown", (e) => {
      this.keys.add(e.code);
      if (e.repeat || !this.locked) return;
      const action = pressedAction(e.code, this.bindings);
      if (action === "reload") this.reload.press();
      if (action === "jump") this.jump.press();
      if (action === "trait") this.ability.press();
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
      const { dyaw, dpitch } = lookDelta(this.sensitivity, this.invertY, e.movementX, e.movementY);
      this.yaw += dyaw;
      this.pitch = clampPitch(this.pitch + dpitch);
    });
  }

  /** Apply settings live (plan interface D5): takes effect on the next mouse move. */
  configure(settings: { sensitivity: number; invertY: boolean; bindings: KeyBindings }): void {
    this.sensitivity = settings.sensitivity;
    this.invertY = settings.invertY;
    // New keys: let go of everything held, so no action sticks (plan key-bindings D7).
    if (!sameKeys(this.bindings, settings.bindings)) {
      this.bindings = { ...settings.bindings };
      this.keys.clear();
      this.dropPresses();
    }
  }

  /** Forget reload, jump and trait presses not yet sent (no real frames while paused or unlocked). */
  dropPresses(): void {
    this.reload.take();
    this.jump.take();
    this.ability.take();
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
    const held = heldInput(this.keys, this.bindings);
    return {
      seq: ++this.seq,
      move_x: held.move_x,
      move_z: held.move_z,
      yaw: this.yaw,
      pitch: this.pitch,
      fire: this.firing,
      reload: this.reload.take(),
      jump: this.jump.take(),
      // Taken first so a tap is consumed even while the key is still held.
      ability: this.ability.take() || held.ability,
      view_tick: 0,
    };
  }
}
