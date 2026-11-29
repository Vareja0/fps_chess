import { afterEach, beforeEach, expect, test } from "vitest";
import { setLanguage } from "../i18n/i18n";
import { authErrorText } from "./auth";
import { fetchLeaderboard } from "./leaderboard";
import { validateName } from "../game/name";

beforeEach(() => setLanguage("pt-BR"));
afterEach(() => setLanguage("en"));

test("L4: REST errors in Brazilian Portuguese (plan translations D5)", async () => {
  expect(authErrorText(401, null)).toBe("Usuário ou senha incorretos");
  expect(authErrorText(429, null, "120")).toBe("Muitas tentativas, tente de novo em 2 min");
  expect(authErrorText(400, { username: "neo", password: "x" })).toBe("A senha deve ter de 8 a 128 caracteres");
  const offline = (async () => {
    throw new TypeError("offline");
  }) as unknown as typeof fetch;
  expect(await fetchLeaderboard(null, offline)).toEqual({ ok: false, error: "Não foi possível conectar ao servidor" });
  expect(validateName("")).toEqual({ ok: false, error: "O nome não pode ficar vazio" });
});
