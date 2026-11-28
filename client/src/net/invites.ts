// The **Invite preview** over REST (plan invite-preview D1, D2, D6). Mirrors
// the JSON of `server/src/gateway/invites.rs` (`Preview`) by hand. Pure apart
// from the injected `fetch`, so tested in node.

/** What a friend sees before joining: the host's display name and the time control id. */
export interface InvitePreviewBody {
  host: string;
  timeControl: string;
}

/** `gone`: the server said 404 (the invite is not open); otherwise the lookup just failed. */
export type InvitePreviewResult = { ok: true; preview: InvitePreviewBody } | { ok: false; gone: boolean };

const isObject = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null;

/** A `GET /api/invites/{code}` body; `null` if malformed. */
export function parseInvitePreview(body: unknown): InvitePreviewBody | null {
  if (!isObject(body) || typeof body.host !== "string" || typeof body.time_control !== "string") return null;
  return { host: body.host, timeControl: body.time_control };
}

/** Look `code` up; never throws. */
export async function previewInvite(code: string, fetchImpl: typeof fetch = fetch): Promise<InvitePreviewResult> {
  try {
    const res = await fetchImpl(`/api/invites/${encodeURIComponent(code)}`);
    if (res.status === 404) return { ok: false, gone: true };
    if (!res.ok) return { ok: false, gone: false };
    const preview = parseInvitePreview(await res.json().catch(() => null));
    return preview ? { ok: true, preview } : { ok: false, gone: false };
  } catch {
    return { ok: false, gone: false };
  }
}
