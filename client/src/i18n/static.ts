// The page's static text (plan translations D4): `index.html` marks it with
// `data-i18n="key"` (text) and `data-i18n-attr="attr:key;attr:key"`
// (placeholder, title, aria-label); this fills both from the current
// language. Run at startup and on every language change. An unknown key
// leaves the element as it is (a test keeps the page and catalogue in step).
import { tr } from "./i18n";

interface Marked {
  getAttribute(name: string): string | null;
  setAttribute(name: string, value: string): void;
  textContent: string | null;
}

interface Root {
  querySelectorAll(selector: string): Iterable<Marked> | ArrayLike<Marked>;
}

export function applyStatic(root: Root): void {
  const text = tr().static as Record<string, string>;
  for (const el of Array.from(root.querySelectorAll("[data-i18n]"))) {
    const value = text[el.getAttribute("data-i18n") ?? ""];
    if (value !== undefined) el.textContent = value;
  }
  for (const el of Array.from(root.querySelectorAll("[data-i18n-attr]"))) {
    for (const pair of (el.getAttribute("data-i18n-attr") ?? "").split(";")) {
      const [attr, key] = pair.split(":");
      const value = text[key ?? ""];
      if (attr && value !== undefined) el.setAttribute(attr, value);
    }
  }
}
