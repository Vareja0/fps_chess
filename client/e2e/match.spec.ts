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
  /** In a duel's first person. */
  inDuel(): boolean;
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

/** Wait until `side` is to move on the board (its player card marked), out of any duel. */
async function awaitTurn(page: Page, side: Side): Promise<void> {
  await expect.poll(() => page.evaluate(() => window.fpsE2E!.inDuel())).toBe(false);
  await expect(page.locator(`#card-${side}.to-move`)).toBeVisible();
}

/** Click a square on the canvas at the point the hook says picks it, read right before the click. */
async function clickSquare(page: Page, name: string): Promise<void> {
  const square = sq(name);
  await expect.poll(() => page.evaluate((s) => window.fpsE2E!.squarePoint(s), square), `${name} is on screen`).not.toBeNull();
  const point = (await page.evaluate((s) => window.fpsE2E!.squarePoint(s), square))!;
  await page.mouse.click(point.x, point.y);
}

async function play(page: Page, side: Side, from: string, to: string): Promise<void> {
  await awaitTurn(page, side);
  await clickSquare(page, from);
  await clickSquare(page, to);
}

/** The History screen's first match, opened: its duel list's text. */
async function firstMatchDuels(page: Page): Promise<string> {
  await page.locator("#gameover-menu").click();
  await page.locator("#m-nav [data-item=history]").click();
  const row = page.locator("#history-list li button.row").first();
  await expect(row).toBeVisible();
  await row.click();
  const region = page.locator("#history-list [role=region]").first();
  await expect(region.locator("li")).toHaveCount(1);
  return (await region.textContent()) ?? "";
}

test("two players are paired and play a match with a duel", async ({ browser }) => {
  // (1) two new accounts; (2) both queue the default 10+0.
  const a = await newPlayer(browser);
  const b = await newPlayer(browser);
  await a.page.locator("#menu-play").click();
  await b.page.locator("#menu-play").click();
  // (3) paired: one of each side.
  const sideA = await sideOf(a.page);
  const sideB = await sideOf(b.page);
  expect(new Set([sideA, sideB])).toEqual(new Set(["white", "black"]));
  const white = sideA === "white" ? a.page : b.page;
  const black = sideA === "white" ? b.page : a.page;

  // (4) 1. e4 d5 2. exd5: a capture.
  await play(white, "white", "e2", "e4");
  await play(black, "black", "d7", "d5");
  await play(white, "white", "e4", "d5");

  // (5) both are in the duel; (6) nobody shoots: it times out and the defender (Black) wins.
  for (const page of [white, black]) {
    await expect.poll(() => page.evaluate(() => window.fpsE2E!.inDuel()), "in the duel").toBe(true);
  }

  // (7) back on the board, Black to move: the attacker is gone and the move list shows the lost capture.
  for (const page of [white, black]) {
    await awaitTurn(page, "black");
    const toggle = page.locator("#moves-toggle");
    if ((await toggle.getAttribute("aria-expanded")) === "false") await toggle.click();
    await expect(page.locator("#moves-list li")).toHaveCount(2);
    await expect(page.locator("#moves-list .lost")).toContainText("exd5");
  }

  // (8) White resigns: two clicks back to back (the confirm window).
  await white.locator("#resign").click();
  await white.locator("#resign").click();

  // (9) both see the result.
  await expect(white.locator("#gameover-text")).toHaveText("You lose — resignation");
  await expect(black.locator("#gameover-text")).toHaveText("You win — resignation");

  // (10) the match and its one duel are in both players' History.
  const whiteDuels = await firstMatchDuels(white);
  expect(whiteDuels).toContain("Lost");
  expect(whiteDuels).toContain("time up");
  const blackDuels = await firstMatchDuels(black);
  expect(blackDuels).toContain("Won");
  expect(blackDuels).toContain("time up");
});
