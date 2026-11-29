// The player's **Language** (plan translations D1–D3): which catalogue every
// visible string comes from. Pure state, no DOM: `main.ts` picks the starting
// language and applies the page's static text (`static.ts`).
import { en, type Catalogue } from "./en";
import { ptBR } from "./ptBR";

export type Language = "en" | "pt-BR";

/** The languages offered in Settings, in order. */
export const LANGUAGES: readonly Language[] = ["en", "pt-BR"];

const CATALOGUES: Record<Language, Catalogue> = { en, "pt-BR": ptBR };
const LOCALES: Record<Language, string> = { en: "en-US", "pt-BR": "pt-BR" };

let current: Language = "en";

export function language(): Language {
  return current;
}

export function setLanguage(lang: Language): void {
  current = lang;
}

/** The current language's catalogue. */
export function tr(): Catalogue {
  return CATALOGUES[current];
}

/** The `Intl` locale for dates and numbers (D7). */
export function locale(): string {
  return LOCALES[current];
}

/** A stored language, or null when it is not one we have. */
export function parseLanguage(value: unknown): Language | null {
  return LANGUAGES.find((l) => l === value) ?? null;
}

/** The starting language (D2): the saved choice, else the first browser language we have, else English. */
export function detectLanguage(saved: Language | null, preferred: readonly string[]): Language {
  if (saved !== null) return saved;
  for (const tag of preferred) {
    const base = tag.toLowerCase().split("-")[0];
    if (base === "pt") return "pt-BR";
    if (base === "en") return "en";
  }
  return "en";
}
