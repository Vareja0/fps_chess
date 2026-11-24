import { readFileSync } from "node:fs";
import { describe, expect, test } from "vitest";
import type { InputFrame, ServerMessage } from "./protocol";
import { decodeFrame, decodeInput, decodeSnapshot, encodeInput, encodeSnapshot } from "./wire";

interface Case {
  name: string;
  kind: "snapshot" | "input";
  message: unknown;
  hex: string;
}

const cases: Case[] = JSON.parse(
  readFileSync(new URL("../../../shared/wire/fixtures.json", import.meta.url), "utf8"),
).cases;

const unhex = (s: string) => new Uint8Array(s.match(/../g)!.map((b) => parseInt(b, 16))).buffer;
const hex = (b: ArrayBuffer) => [...new Uint8Array(b)].map((x) => x.toString(16).padStart(2, "0")).join("");

type Snapshot = Extract<ServerMessage, { type: "snapshot" }>;

describe("wire codec (plan binary-wire T1)", () => {
  for (const c of cases) {
    test(`${c.name}: decodes to its message and encodes back to its bytes`, () => {
      if (c.kind === "snapshot") {
        const msg = c.message as Snapshot;
        expect(decodeSnapshot(unhex(c.hex))).toEqual(msg);
        expect(hex(encodeSnapshot(msg))).toBe(c.hex);
      } else {
        const frame = c.message as InputFrame;
        expect(hex(encodeInput(frame))).toBe(c.hex);
        expect(decodeInput(unhex(c.hex))).toEqual(frame);
      }
    });
  }
});

describe("wire codec rejects malformed frames (T2)", () => {
  const good = new Uint8Array(unhex(cases.find((c) => c.name === "snapshot with 2 players and 2 shots")!.hex));
  const edited = (edit: (b: number[]) => void) => {
    const b = [...good];
    edit(b);
    return new Uint8Array(b).buffer;
  };
  test.each([
    ["version 3", (b: number[]) => (b[0] = 3)],
    ["version 1 (no body pose)", (b: number[]) => (b[0] = 1)],
    ["kind 3", (b: number[]) => (b[1] = 3)],
    ["short", (b: number[]) => b.pop()],
    ["extra byte", (b: number[]) => b.push(0)],
    ["entity kind 1", (b: number[]) => (b[11 + 4] = 1)],
    ["flag bit 4", (b: number[]) => (b[11 + 15] |= 0x10)],
    ["bad UTF-8 in a name", (b: number[]) => (b[11 + 6] = 0xff)],
    ["has-hit 2", (b: number[]) => (b[b.length - 39 + 4] = 2)],
    ["a miss with a hit id", (b: number[]) => (b[b.length - 39 + 5] = 9)],
  ])("%s → null", (_, edit) => {
    expect(decodeSnapshot(edited(edit))).toBeNull();
  });

  test("decodeInput rejects a bad version, an unknown flag and a short frame", () => {
    const input = new Uint8Array(unhex(cases.find((c) => c.kind === "input")!.hex));
    const patched = (i: number, v: number) => {
      const b = new Uint8Array(input);
      b[i] = v;
      return b.buffer;
    };
    expect(decodeInput(patched(0, 3))).toBeNull();
    expect(decodeInput(patched(22, 0x10))).toBeNull();
    expect(decodeInput(input.slice(0, 26).buffer)).toBeNull();
    expect(decodeSnapshot(input.buffer)).toBeNull(); // an input is no snapshot
  });
});

describe("decodeFrame (T3)", () => {
  test("text is JSON, including the server's text snapshot fallback", () => {
    expect(decodeFrame('{"type":"pong","t":1}')).toEqual({ type: "pong", t: 1 });
    const snap = { type: "snapshot", tick: 1, ack_input_seq: 0, entities: [], shots: [] };
    expect(decodeFrame(JSON.stringify(snap))).toEqual(snap);
  });

  test("a binary snapshot decodes; garbage bytes give null", () => {
    const c = cases.find((c) => c.kind === "snapshot")!;
    expect(decodeFrame(unhex(c.hex))).toEqual(c.message);
    expect(decodeFrame(new Uint8Array([0xff, 0x00]).buffer)).toBeNull();
    expect(decodeFrame("{not json")).toBeNull();
  });
});
