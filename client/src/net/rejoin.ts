// When to try rejoining after the socket dropped during a duel (plan D23).
// Pure: the caller owns the timer and the socket.

/** How long a rejoin is worth trying: the server's grace period. */
export const REJOIN_WINDOW_MS = 15_000;
const RETRY_EVERY_MS = 1_000;

/** Time of the next attempt, or `null` to give up. */
export function nextRejoinAttempt(closedAt: number, now: number): number | null {
  return now - closedAt < REJOIN_WINDOW_MS ? now + RETRY_EVERY_MS : null;
}
