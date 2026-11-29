// Display-name validation for the menu (plan interface D2). Mirrors the
// server guest's charset and counting (`auth::guest` in
// server/src/services/auth.rs — the two must stay in step): Unicode
// letter/number, space, `_`, `-`; at most 24 code points after trimming.
// The guest strips what the client rejects; the server still sanitizes.
import { tr } from "../i18n/i18n";

const MAX_NAME_LEN = 24;
const ALLOWED = /^[\p{L}\p{N}_\- ]$/u;

export type NameResult = { ok: true; name: string } | { ok: false; error: string };

export function validateName(raw: string): NameResult {
  const name = raw.trim();
  if (name === "") return { ok: false, error: tr().name.empty };
  if ([...name].length > MAX_NAME_LEN) {
    return { ok: false, error: tr().name.tooLong };
  }
  for (const ch of name) {
    if (!ALLOWED.test(ch)) {
      return { ok: false, error: tr().name.chars };
    }
  }
  return { ok: true, name };
}
