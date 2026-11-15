// A key press remembered until it is taken once (e.g. R → one reload frame).
export class Latch {
  private pressed = false;

  press(): void {
    this.pressed = true;
  }

  /** True once per press. */
  take(): boolean {
    const was = this.pressed;
    this.pressed = false;
    return was;
  }
}
