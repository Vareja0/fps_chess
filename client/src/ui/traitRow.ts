// The HUD's trait row (plan traits D12): the trait's name, whether it is
// ready or running, and the cooldown ring. It resets once when the duel HUD
// goes away and writes to the page only what changed (plan trait-row-reset).
import type { TraitHudView } from "./text";

/** What the row needs of an element: an `HTMLElement` fits; tests pass fakes. */
export interface RowElement {
  textContent: string | null;
  classList: { toggle(token: string, force: boolean): boolean };
  style: { setProperty(name: string, value: string): void };
}

/** What the row shows; `p` is the ring's last `--p`, if any. */
interface Shown {
  name: string;
  ready: boolean;
  active: boolean;
  ringHidden: boolean;
  p?: string;
}

/** The markup's initial state, and the row outside a duel. */
const CLEARED: Shown = { name: "", ready: false, active: false, ringHidden: true };

export class TraitRow {
  private shown: Shown = { ...CLEARED };

  constructor(private els: { name: RowElement; row: RowElement; ring: RowElement }) {}

  /** Show `view`, or clear the row (`null`: outside a duel). */
  set(view: TraitHudView | null): void {
    const next: Shown = view
      ? {
          name: view.name,
          ready: view.ready && !view.active,
          active: view.active,
          ringHidden: view.cooldown === null,
          // A view with no cooldown keeps the last `--p` (the ring is hidden; D5).
          p: view.cooldown === null ? this.shown.p : String(view.cooldown),
        }
      : { ...CLEARED };
    const was = this.shown;
    const { name, row, ring } = this.els;
    if (next.name !== was.name) name.textContent = next.name;
    if (next.ready !== was.ready) row.classList.toggle("ready", next.ready);
    if (next.active !== was.active) row.classList.toggle("active", next.active);
    if (next.ringHidden !== was.ringHidden) ring.classList.toggle("hidden", next.ringHidden);
    if (next.p !== undefined && next.p !== was.p) ring.style.setProperty("--p", next.p);
    this.shown = next;
  }
}
