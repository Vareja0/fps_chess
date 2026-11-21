import { describe, expect, test } from "vitest";
import { answerAction, lateLogoutSteps } from "./answer";
import type { HistoryResult } from "./history";
import type { ProfileResult } from "./profile";

describe("answerAction (plan history-screen G1, player-hub P3)", () => {
  const ok: HistoryResult = { ok: true, matches: [] };
  const error: HistoryResult = { ok: false, expired: false, error: "x" };
  const expired: HistoryResult = { ok: false, expired: true };
  const request = { seq: 2, token: "a" };
  const current = { latestSeq: 2, token: "a" as string | null, visible: true };

  test("the latest answer on a visible page renders, or logs out to the menu", () => {
    expect(answerAction(ok, request, current)).toBe("render");
    expect(answerAction(error, request, current)).toBe("render");
    expect(answerAction(expired, request, current)).toBe("logout-and-menu");
  });

  test("a superseded or hidden answer is ignored, but an expiry still logs out", () => {
    for (const now of [
      { ...current, latestSeq: 3 },
      { ...current, visible: false },
    ]) {
      expect(answerAction(ok, request, now)).toBe("ignore");
      expect(answerAction(error, request, now)).toBe("ignore");
      expect(answerAction(expired, request, now)).toBe("logout");
    }
  });

  test("an answer never acts for a login that is gone", () => {
    for (const token of ["b", null]) {
      const now = { ...current, token };
      expect(answerAction(expired, request, now)).toBe("ignore");
      expect(answerAction(ok, request, now)).toBe("ignore");
      expect(answerAction(error, request, now)).toBe("ignore");
    }
  });

  test("two halves of one open: after a 401 logs out, the other answer is ignored", () => {
    // 401 first: logged out (token gone), then the 200 or the second 401 lands.
    expect(answerAction(expired, request, current)).toBe("logout-and-menu");
    const loggedOut = { ...current, token: null };
    expect(answerAction(ok, request, loggedOut)).toBe("ignore");
    expect(answerAction(expired, request, loggedOut)).toBe("ignore");
  });

  test("a profile answer is judged the same way", () => {
    const profile: ProfileResult = { ok: false, expired: true };
    expect(answerAction(profile, request, current)).toBe("logout-and-menu");
  });
});

describe("lateLogoutSteps (plan player-hub P7)", () => {
  test("queued: leave the queue, or drop a join not sent yet, then the guest menu", () => {
    expect(lateLogoutSteps({ inQueue: true, joinSent: true, screen: "matchmaking" })).toEqual({
      leaveQueue: true,
      clearJoin: false,
      toGuestMenu: true,
    });
    expect(lateLogoutSteps({ inQueue: true, joinSent: false, screen: "matchmaking" })).toEqual({
      leaveQueue: false,
      clearJoin: true,
      toGuestMenu: true,
    });
  });

  test("on an account-only page or Home: the guest menu", () => {
    for (const screen of ["profile", "history", "menu"]) {
      expect(lateLogoutSteps({ inQueue: false, joinSent: false, screen })).toEqual({
        leaveQueue: false,
        clearJoin: false,
        toGuestMenu: true,
      });
    }
  });

  test("on How to play, Settings or in a game: nothing more", () => {
    for (const screen of ["howto", "settings", null]) {
      expect(lateLogoutSteps({ inQueue: false, joinSent: false, screen })).toEqual({
        leaveQueue: false,
        clearJoin: false,
        toGuestMenu: false,
      });
    }
  });
});
