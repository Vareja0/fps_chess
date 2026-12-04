import { expect, test } from "vitest";
import { restartBannerText } from "./restartBanner";
import { setLanguage } from "../i18n/i18n";

// F3 (plan server-restart D11)
test("the restart banner counts down to the grace's end and stops at 0:00", () => {
  setLanguage("en");
  expect(restartBannerText(300_000, 1_000)).toBe("Server restarting — finish your match (4:59)");
  expect(restartBannerText(300_000, 240_500)).toBe("Server restarting — finish your match (0:59)");
  expect(restartBannerText(300_000, 400_000)).toBe("Server restarting — finish your match (0:00)");
});
