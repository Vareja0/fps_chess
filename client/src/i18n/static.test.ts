import { readFileSync } from "node:fs";
import { afterEach, describe, expect, test } from "vitest";
import { applyStatic } from "./static";
import { setLanguage } from "./i18n";
import { en } from "./en";

afterEach(() => setLanguage("en"));

const html = readFileSync(new URL("../../index.html", import.meta.url), "utf8");

/** A DOM-free element: its attributes and text. */
function fakeElement(attrs: Record<string, string>, text = "") {
  const el = {
    attrs: { ...attrs },
    textContent: text,
    getAttribute: (name: string) => el.attrs[name] ?? null,
    setAttribute: (name: string, value: string) => {
      el.attrs[name] = value;
    },
  };
  return el;
}

function fakeRoot(elements: ReturnType<typeof fakeElement>[]) {
  return {
    querySelectorAll: (selector: string) => {
      const attr = /^\[(.+)\]$/.exec(selector)![1];
      return elements.filter((e) => e.attrs[attr] !== undefined);
    },
  };
}

describe("the page's static text (plan translations D4)", () => {
  test("L2: every key index.html names is in the catalogue", () => {
    const keys = [...html.matchAll(/data-i18n="([^"]+)"/g)].map((m) => m[1]);
    const attrKeys = [...html.matchAll(/data-i18n-attr="([^"]+)"/g)].flatMap((m) => m[1].split(";").map((p) => p.split(":")[1]));
    expect(keys.length).toBeGreaterThan(50);
    for (const key of [...keys, ...attrKeys]) expect(Object.keys(en.static), key).toContain(key);
  });

  test("L2: the English catalogue holds the page's own English text", () => {
    for (const m of html.matchAll(/data-i18n="([^"]+)"[^>]*>([^<]*)</g)) {
      expect(en.static[m[1] as keyof typeof en.static], m[1]).toBe(m[2]);
    }
  });

  test("L6: text and attributes are filled from the current language", () => {
    const button = fakeElement({ "data-i18n": "logIn" }, "Log in");
    const input = fakeElement({ "data-i18n-attr": "placeholder:password;aria-label:passwordToDeleteTheAccount", placeholder: "Password" });
    const unknown = fakeElement({ "data-i18n": "noSuchKey" }, "kept");
    const root = fakeRoot([button, input, unknown]);
    setLanguage("pt-BR");
    applyStatic(root);
    expect(button.textContent).toBe("Entrar");
    expect(input.attrs.placeholder).toBe("Senha");
    expect(input.attrs["aria-label"]).toBe("Senha para excluir a conta");
    expect(unknown.textContent).toBe("kept");
    setLanguage("en");
    applyStatic(root);
    expect(button.textContent).toBe("Log in");
    expect(input.attrs.placeholder).toBe("Password");
  });
});
