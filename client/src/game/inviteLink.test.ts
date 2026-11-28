import { describe, expect, test } from "vitest";
import { inviteLink, readInvite } from "./inviteLink";

describe("invite links (plan private-match U1)", () => {
  test("reads the join code, uppercased, and the search without it", () => {
    expect(readInvite("?join=abcd2345&x=1")).toEqual({ code: "ABCD2345", rest: "?x=1" });
    expect(readInvite("?x=1&join=ABCD2345")).toEqual({ code: "ABCD2345", rest: "?x=1" });
    expect(readInvite("?join=ABCD2345")).toEqual({ code: "ABCD2345", rest: "" });
    expect(readInvite("?join=%20abcd2345%20")).toEqual({ code: "ABCD2345", rest: "" });
  });

  test("no join, or not a code: no invite, but the join is still stripped", () => {
    expect(readInvite("?x=1")).toEqual({ code: null, rest: "?x=1" });
    expect(readInvite("")).toEqual({ code: null, rest: "" });
    expect(readInvite("?join=")).toEqual({ code: null, rest: "" });
    expect(readInvite("?join=abc")).toEqual({ code: null, rest: "" });
    // O, 0, 1, I and L are not in the alphabet.
    expect(readInvite("?join=ABCD234O&x=1")).toEqual({ code: null, rest: "?x=1" });
    expect(readInvite("?join=ABCD23450")).toEqual({ code: null, rest: "" });
  });

  test("builds the link a friend opens", () => {
    expect(inviteLink("https://chess.example", "ABCD2345")).toBe("https://chess.example/?join=ABCD2345");
  });
});
