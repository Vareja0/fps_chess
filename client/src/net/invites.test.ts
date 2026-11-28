import { describe, expect, test } from "vitest";
import { parseInvitePreview, previewInvite } from "./invites";

function fakeFetch(status: number, body: unknown) {
  const urls: string[] = [];
  const impl = (async (url: string) => {
    urls.push(url);
    return new Response(body === undefined ? null : JSON.stringify(body), { status });
  }) as unknown as typeof fetch;
  return { impl, urls };
}

describe("invite preview over REST (plan invite-preview N1, N2)", () => {
  test("N1 parses the host and the time control", () => {
    expect(parseInvitePreview({ host: "neo", time_control: "3+2" })).toEqual({ host: "neo", timeControl: "3+2" });
    for (const bad of [null, {}, { host: "neo" }, { time_control: "3+2" }, { host: 1, time_control: "3+2" }, { host: "neo", time_control: 3 }]) {
      expect(parseInvitePreview(bad)).toBeNull();
    }
  });

  test("N2 asks /api/invites/{code}; 404 is gone, anything else wrong is not", async () => {
    const ok = fakeFetch(200, { host: "neo", time_control: "3+2" });
    expect(await previewInvite("ABCD2345", ok.impl)).toEqual({ ok: true, preview: { host: "neo", timeControl: "3+2" } });
    expect(ok.urls).toEqual(["/api/invites/ABCD2345"]);
    const encoded = fakeFetch(404, { error: "invite not found" });
    await previewInvite("A/B?", encoded.impl);
    expect(encoded.urls).toEqual(["/api/invites/A%2FB%3F"]);
    expect(await previewInvite("ABCD2345", fakeFetch(404, { error: "invite not found" }).impl)).toEqual({ ok: false, gone: true });
    expect(await previewInvite("ABCD2345", fakeFetch(500, null).impl)).toEqual({ ok: false, gone: false });
    expect(await previewInvite("ABCD2345", fakeFetch(200, { host: "neo" }).impl)).toEqual({ ok: false, gone: false });
    const down = (async () => {
      throw new TypeError("fetch failed");
    }) as unknown as typeof fetch;
    expect(await previewInvite("ABCD2345", down)).toEqual({ ok: false, gone: false });
  });
});
