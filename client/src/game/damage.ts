// Damage indicator strength (plan: docs/plans/duel-view.md, D4). Pure.

/** Health lost that gives a full-strength flash. */
const FULL_FLASH_DAMAGE = 40;

/** Peak opacity of the red edge flash when health goes from `prev` to `now`. */
export function damageFlash(prev: number | null, now: number): number {
  if (prev === null || now >= prev) return 0;
  return Math.min(1, (prev - now) / FULL_FLASH_DAMAGE);
}
