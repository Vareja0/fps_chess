// The hub bar's rule (plan player-hub D2): pure, so tested in node; `menu.ts`
// applies it on every screen change and every login or logout.

/** The screens that are hub pages, by id (`menu` is Home). */
export const HUB_PAGES = ["menu", "profile", "history", "howto", "settings"] as const;

/** Whether the bar shows over `screen` (an id, `null` = no screen) and which page is current. */
export function hubBar(screen: string | null, loggedIn: boolean): { visible: boolean; current: string | null } {
  const page = loggedIn && screen !== null && (HUB_PAGES as readonly string[]).includes(screen);
  return page ? { visible: true, current: screen } : { visible: false, current: null };
}
