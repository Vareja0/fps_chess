// What a late REST answer may do (plan history-screen D10, player-hub D11):
// the History, Home and Profile pages all fetch, and an answer can land after
// the player moved on, logged out or logged in again. Pure, tested in node.

/** Any hub fetch result: `HistoryResult` and `ProfileResult` both fit. */
export type Answer = { ok: true } | { ok: false; expired: boolean };

export type AnswerAction = "render" | "logout-and-menu" | "logout" | "ignore";

/**
 * What to do with an answer to `request`, given the state `now`: only the
 * login that sent a request may act on its answer; it renders only as the
 * latest request of a page that still shows.
 */
export function answerAction(
  result: Answer,
  request: { seq: number; token: string },
  now: { latestSeq: number; token: string | null; visible: boolean },
): AnswerAction {
  if (now.token !== request.token) return "ignore";
  const current = request.seq === now.latestSeq && now.visible;
  if (!result.ok && result.expired) return current ? "logout-and-menu" : "logout";
  return current ? "render" : "ignore";
}

export interface LateLogoutSteps {
  /** Tell the server to drop the queued join (it was sent under the dead token). */
  leaveQueue: boolean;
  /** Drop a join still waiting for the socket, so it is never sent as a guest. */
  clearJoin: boolean;
  /** Show the guest menu with "Login expired — play as guest". */
  toGuestMenu: boolean;
}

/**
 * The steps after a `logout` answer (a 401 for a page no longer showing,
 * player-hub D11): queued, leave the queue; on an account-only page or Home,
 * the guest menu; elsewhere (How to play, Settings, a game) nothing more.
 */
export function lateLogoutSteps(state: { inQueue: boolean; joinSent: boolean; screen: string | null }): LateLogoutSteps {
  if (state.inQueue) return { leaveQueue: state.joinSent, clearJoin: !state.joinSent, toGuestMenu: true };
  const accountPage = state.screen === "menu" || state.screen === "profile" || state.screen === "history";
  return { leaveQueue: false, clearJoin: false, toGuestMenu: accountPage };
}
