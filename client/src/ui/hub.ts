// The hub bar's rule (plan player-hub D2): pure, so tested in node; `menu.ts`
// applies it on every screen change and every login or logout.

/** The screens that are hub pages, by id (`menu` is Home). */
export const HUB_PAGES = ["menu", "profile", "history", "howto", "settings"] as const;

/** Whether the bar shows over `screen` (an id, `null` = no screen) and which page is current. */
export function hubBar(screen: string | null, loggedIn: boolean): { visible: boolean; current: string | null } {
  const page = loggedIn && screen !== null && (HUB_PAGES as readonly string[]).includes(screen);
  return page ? { visible: true, current: screen } : { visible: false, current: null };
}

/** Screens that are whole pages, like a chess site's: the board is never seen behind them (plan player-hub D20). */
const FULL_PAGES: readonly string[] = [...HUB_PAGES, "matchmaking", "splash"];

/** Whether `screen` hides the game entirely, so the scene need not render. */
export function coversGame(screen: string | null): boolean {
  return screen !== null && FULL_PAGES.includes(screen);
}
