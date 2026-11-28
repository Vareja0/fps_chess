// Invite links of a **Private match** (plan private-match D3, D5): pure, so
// tested in node. The server is the authority on codes; this only keeps
// obviously bad ones from reaching the Ready card.

/** The **Invite code** alphabet: no 0, O, 1, I or L (D3). */
const CODE = /^[ABCDEFGHJKMNPQRSTUVWXYZ2-9]{8}$/;

/**
 * The invite code in a page's `location.search` (`?join=…`), trimmed and
 * uppercased, or `null` if there is none or it is not a code; and the search
 * without `join` (`""` when nothing is left), for `history.replaceState`.
 */
export function readInvite(search: string): { code: string | null; rest: string } {
  const params = new URLSearchParams(search);
  const raw = params.get("join");
  params.delete("join");
  const left = params.toString();
  const code = raw === null ? null : raw.trim().toUpperCase();
  return { code: code !== null && CODE.test(code) ? code : null, rest: left ? `?${left}` : "" };
}

/** The link a friend opens to join `code`. */
export function inviteLink(origin: string, code: string): string {
  return `${origin}/?join=${code}`;
}
