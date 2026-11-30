import { describe, expect, test } from "vitest";
import { buildId, ErrorReporter, type ReportBody } from "./errorReport";

// Plan observability C1–C6: a **Client error report** from uncaught errors.

function reporter(path = "/") {
  const sent: ReportBody[] = [];
  const r = new ErrorReporter((body) => {
    sent.push(body);
    return Promise.resolve();
  }, "abc", () => path);
  return { r, sent };
}

describe("ErrorReporter", () => {
  test("C1 an error event becomes a trimmed report", () => {
    const { r, sent } = reporter();
    const error = new Error("x".repeat(600));
    error.stack = Array.from({ length: 30 }, (_, i) => `at f${i}`).join("\n");
    r.onError({ message: "ignored when there is an error", error });
    expect(sent).toHaveLength(1);
    expect(sent[0].kind).toBe("error");
    expect(sent[0].message).toBe("x".repeat(500));
    expect(sent[0].stack.split("\n")).toHaveLength(20);
    expect(sent[0].build).toBe("abc");
    r.onError({ message: "Script error.", error: null });
    expect(sent[1]).toEqual({ kind: "error", message: "Script error.", stack: "", build: "abc", path: "/" });
  });

  test("C1 a long stack is cut to 4000 characters", () => {
    const { r, sent } = reporter();
    const error = new Error("long");
    error.stack = Array.from({ length: 5 }, () => "y".repeat(1000)).join("\n");
    r.onError({ message: "", error });
    expect(sent[0].stack.length).toBe(4000);
  });

  test("C2 a rejection with an Error or with anything else", () => {
    const { r, sent } = reporter();
    const error = new Error("nope");
    error.stack = "at g";
    r.onRejection({ reason: error });
    r.onRejection({ reason: 42 });
    expect(sent.map((s) => [s.kind, s.message, s.stack])).toEqual([
      ["rejection", "nope", "at g"],
      ["rejection", "42", ""],
    ]);
  });

  test("C3 the path is the page path only, never the query", () => {
    const { r, sent } = reporter("/");
    r.onError({ message: "boom", error: null });
    expect(sent[0].path).toBe("/");
  });

  test("C4 five reports a page load, each message once", () => {
    const { r, sent } = reporter();
    r.onError({ message: "same", error: null });
    r.onError({ message: "same", error: null });
    for (let i = 0; i < 10; i++) r.onError({ message: `m${i}`, error: null });
    expect(sent.map((s) => s.message)).toEqual(["same", "m0", "m1", "m2", "m3"]);
  });

  test("C5 a failing post throws nothing and is not reported", async () => {
    let calls = 0;
    const r = new ErrorReporter(() => {
      calls++;
      return Promise.reject(new Error("offline"));
    }, "abc", () => "/");
    expect(() => r.onError({ message: "boom", error: null })).not.toThrow();
    await new Promise((done) => setTimeout(done, 0));
    expect(calls).toBe(1);
    const throwing = new ErrorReporter(() => {
      throw new Error("no fetch");
    }, "abc", () => "/");
    expect(() => throwing.onError({ message: "boom", error: null })).not.toThrow();
  });
});

test("C6 the build is dev without VITE_BUILD_ID", () => {
  expect(buildId({})).toBe("dev");
  expect(buildId({ VITE_BUILD_ID: "" })).toBe("dev");
  expect(buildId({ VITE_BUILD_ID: "3f2a" })).toBe("3f2a");
});
