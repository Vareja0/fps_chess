import { afterEach, describe, expect, test } from "vitest";
import { detectLanguage, language, locale, parseLanguage, setLanguage, tr } from "./i18n";
import { en } from "./en";
import { ptBR } from "./ptBR";

afterEach(() => setLanguage("en"));

describe("language (plan translations D2, D3)", () => {
  test("L1: a saved choice wins, else the browser's first known language, else English", () => {
    expect(detectLanguage("pt-BR", ["en-US"])).toBe("pt-BR");
    expect(detectLanguage("en", ["pt-BR"])).toBe("en");
    expect(detectLanguage(null, ["pt-PT", "en"])).toBe("pt-BR");
    expect(detectLanguage(null, ["pt"])).toBe("pt-BR");
    expect(detectLanguage(null, ["fr", "en-GB", "pt-BR"])).toBe("en");
    expect(detectLanguage(null, ["fr"])).toBe("en");
    expect(detectLanguage(null, [])).toBe("en");
  });

  test("L1: only a known language parses", () => {
    expect(parseLanguage("pt-BR")).toBe("pt-BR");
    expect(parseLanguage("en")).toBe("en");
    expect(parseLanguage("fr")).toBeNull();
    expect(parseLanguage(3)).toBeNull();
    expect(parseLanguage(undefined)).toBeNull();
  });

  test("L7: setting the language switches the catalogue and the locale", () => {
    expect(language()).toBe("en");
    expect(tr()).toBe(en);
    expect(locale()).toBe("en-US");
    setLanguage("pt-BR");
    expect(language()).toBe("pt-BR");
    expect(tr()).toBe(ptBR);
    expect(locale()).toBe("pt-BR");
  });
});

/** Every key path with its kind: "string", "function" or nested. */
function shape(o: Record<string, unknown>, at = ""): string[] {
  return Object.entries(o).flatMap(([k, v]) =>
    v !== null && typeof v === "object" && !Array.isArray(v)
      ? shape(v as Record<string, unknown>, `${at}${k}.`)
      : [`${at}${k}:${Array.isArray(v) ? "array" : typeof v}`],
  );
}

describe("catalogues (plan translations D3)", () => {
  test("L2: pt-BR has exactly English's keys, each of the same kind", () => {
    expect(shape(ptBR).sort()).toEqual(shape(en).sort());
  });

  test("L2: no pt-BR text is left empty", () => {
    const strings = (o: unknown): string[] =>
      typeof o === "string" ? [o] : o !== null && typeof o === "object" ? Object.values(o).flatMap(strings) : [];
    expect(strings(ptBR).filter((s) => s.trim() === "")).toEqual([]);
  });
});
