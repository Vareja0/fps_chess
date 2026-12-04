import { tr } from "../i18n/i18n";

/**
 * The HUD's **restart banner** during a **Server restart** (plan
 * server-restart D11): the time left to `endsAt` as m:ss, never below 0:00.
 */
export function restartBannerText(endsAt: number, now: number): string {
  const secs = Math.max(0, Math.floor((endsAt - now) / 1000));
  const time = `${Math.floor(secs / 60)}:${String(secs % 60).padStart(2, "0")}`;
  return tr().flow.restartBanner(time);
}
