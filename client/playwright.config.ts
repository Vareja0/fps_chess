// The end-to-end smoke test (plan e2e-smoke D5): two browsers play a match against the real server serving the built
// client. Prerequisites: `cargo build -p server`, `npm run build`, PostgreSQL and Redis (`docker compose up -d`).
import { defineConfig, devices } from "@playwright/test";

const CI = !!process.env.CI;
const PORT = 3000;

export default defineConfig({
  testDir: "e2e",
  timeout: 120_000,
  expect: { timeout: 20_000 },
  retries: CI ? 1 : 0,
  workers: 1,
  reporter: CI ? [["list"], ["html", { open: "never" }]] : "list",
  use: {
    baseURL: `http://127.0.0.1:${PORT}`,
    locale: "en-US",
    screenshot: "only-on-failure",
    trace: "retain-on-failure",
  },
  projects: [
    {
      name: "chromium",
      use: {
        ...devices["Desktop Chrome"],
        // Software WebGL in headless CI (no GPU).
        launchOptions: { args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"] },
      },
    },
  ],
  webServer: {
    command: "../target/debug/server",
    url: `http://127.0.0.1:${PORT}/`,
    // Locally a server already on the port is reused: it must have DUEL_TIME_LIMIT_SECS=3, or the duel waits 60 s
    // and the test times out. Stop it first, or start it with these variables.
    reuseExistingServer: !CI,
    timeout: 60_000,
    env: {
      BIND_ADDR: `127.0.0.1:${PORT}`,
      STATIC_DIR: "dist",
      DUEL_TIME_LIMIT_SECS: "3",
      DATABASE_URL: process.env.DATABASE_URL ?? "postgres://fps_chess:fps_chess@localhost:5432/fps_chess",
      REDIS_URL: process.env.REDIS_URL ?? "redis://127.0.0.1:6379",
      RUST_LOG: "info",
    },
  },
});
