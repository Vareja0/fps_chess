import type { Screen } from "../game/clientFlow";
import type { AccountSummary } from "../net/protocol";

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
const FULL_PAGES: readonly string[] = ["menu", "profile", "history", "howto", "settings", "matchmaking", "splash"];

/** Whether `screen` hides the game entirely, so the scene need not render. */
export function coversGame(screen: string | null): boolean {
  return screen !== null && FULL_PAGES.includes(screen);
}

/** A **Header** nav item; `play` is the page the flow calls `menu` (plan menu-redesign D2). */
export type HeaderItem = "play" | "profile" | "history" | "howto" | "settings";

export interface HeaderView {
  visible: boolean;
  items: HeaderItem[];
  current: HeaderItem | null;
  /** While searching: navigation and log in / out are disabled. */
  locked: boolean;
}

const GUEST_ITEMS: readonly HeaderItem[] = ["play", "howto", "settings"];
const ACCOUNT_ITEMS: readonly HeaderItem[] = ["play", "profile", "history", "howto", "settings"];

/** The menu page a screen shows (the Play page for `menu` and searching), or `null` (no menu page). */
export function page(screen: Screen): HeaderItem | null {
  switch (screen) {
    case "menu":
    case "matchmaking":
      return "play";
    case "profile":
    case "history":
    case "howto":
    case "settings":
      return screen;
    default:
      return null;
  }
}

/** The **Header** over `screen`: on every menu page, for guests and accounts (plan menu-redesign D2). */
export function header(screen: Screen, account: AccountSummary | null): HeaderView {
  const shown = page(screen);
  if (shown === null) return { visible: false, items: [], current: null, locked: false };
  const items = [...(account ? ACCOUNT_ITEMS : GUEST_ITEMS)];
  return { visible: true, items, current: items.includes(shown) ? shown : null, locked: screen === "matchmaking" };
}

/** Header Log in: focus the login field now? Only a guest's pending request on the Play page (D17). */
export function loginFocus(pending: boolean, screen: Screen, account: AccountSummary | null): boolean {
  return pending && screen === "menu" && account === null;
}
