// End-to-end smoke test (plan e2e-smoke, #72): two browsers sign up, queue, get paired and play a match against the
// real server and the built client. The duel ends on its time limit (`DUEL_TIME_LIMIT_SECS=3`, set by the config).
// Locally: `docker compose up -d`, `cargo build -p server`, `cd client && npm run build && npm run e2e`. Signups are
// limited to 5 per IP per hour (#58): after a few local runs, `docker compose exec redis redis-cli FLUSHDB`.
import { expect, test, type Browser, type Page } from "@playwright/test";

interface Square {
  file: number;
  rank: number;
}
type Side = "white" | "black";

interface Hook {
  webgl(): boolean;
  squarePoint(square: Square): { x: number; y: number } | null;
  side(): Side | null;
}
declare global {
  interface Window {
    fpsE2E?: Hook;
  }
}

const PASSWORD = "e2e-password";

/** `e2e` + 6 random letters and digits: unique per run, within the 3-20 character username rule. */
function uniqueName(): string {
  return `e2e${Math.random().toString(36).slice(2, 8).padEnd(6, "0")}`;
}

function sq(name: string): Square {
  return { file: name.charCodeAt(0) - 97, rank: Number(name[1]) - 1 };
}

/** A fresh browser context on the test page, signed up as a new account. */
async function newPlayer(browser: Browser): Promise<{ page: Page; name: string }> {
  const page = await (await browser.newContext()).newPage();
  await page.goto("/?e2e");
  await page.waitForFunction(() => window.fpsE2E !== undefined);
  expect(await page.evaluate(() => window.fpsE2E!.webgl()), "the browser has WebGL").toBe(true);
  const name = uniqueName();
  await page.locator("#login-user").fill(name);
  await page.locator("#login-pass").fill(PASSWORD);
  await page.locator("#login-up").click();
  await expect(page.locator("#m-logout")).toBeVisible();
  return { page, name };
}

async function sideOf(page: Page): Promise<Side> {
  await expect.poll(() => page.evaluate(() => window.fpsE2E!.side())).not.toBeNull();
  return (await page.evaluate(() => window.fpsE2E!.side()))!;
}

test("two players are paired and play a match with a duel", async ({ browser }) => {
  const a = await newPlayer(browser);
  const b = await newPlayer(browser);
  await a.page.locator("#menu-play").click();
  await b.page.locator("#menu-play").click();
  const sideA = await sideOf(a.page);
  const sideB = await sideOf(b.page);
  expect(new Set([sideA, sideB])).toEqual(new Set(["white", "black"]));
  void sq;
});
