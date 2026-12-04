# Plan: end-to-end smoke test (two browsers play a match)

Issue: #72. Relies on: [GLOSSARY.md](../../GLOSSARY.md) (**Queue**, **Time control**, **Capture**, **Duel**,
**Duel countdown**, **Time limit**, **Failed capture**, **Move list**, **Duel mark**, **Result**, **Match history**),
[plan postgres-ci-tests](postgres-ci-tests.md) and [plan redis-ci-tests](redis-ci-tests.md) (CI services), [plan
history-duels](history-duels.md) (the History screen's duel rows), [plan move-list](move-list.md). No new glossary term
(test machinery, not the game's language) and no ADR (the setting is small and easy to undo).

## Goal

One Playwright test in CI drives two browsers through a whole match against the real server and the built client:
signup, queue, pairing, moves by real canvas clicks, a capture's duel ending by timeout, the board after it,
resignation, the game-over screen, and the match and its duel on both players' History screens. A regression where
client and server stop fitting together fails CI.

## Out of scope

- Shooting, movement or pointer lock in the duel (the duel ends on its **Time limit**).
- Other browsers than Chromium; other flows (private match, bot, practice, rematch, rejoin).
- Visual comparison (screenshots only on failure).

## Decisions

| # | Decision |
|---|---|
| D1 | **Real canvas clicks.** Playwright clicks the canvas at each square's screen point. A read-only test hook `window.fpsE2E` exists only when the page URL's query has the `e2e` parameter (`/?e2e`): `squarePoint(square: {file, rank}) → {x, y}` (page CSS pixels: the square's centre on the board top, projected through the board camera, plus the canvas's offset) and `side() → "white" \| "black" \| null` (`match.mySide`). It sends nothing and changes nothing. The pure check `e2eEnabled(search: string): boolean` (`new URLSearchParams(search).has("e2e")`) lives in `client/src/game/e2e.ts`; `Scene.screenPoint(square)` does the projection. |
| D2 | **Duel time limit setting.** Server env `DUEL_TIME_LIMIT_SECS`: unset or empty → 60 s (today's `DUEL_TIME_LIMIT`); an integer 1–60 → that many seconds; anything else (0, 61, `abc`, `-1`, `2.5`) → startup error naming the variable. Parsed by `config::parse_duel_time_limit(Option<&str>) -> anyhow::Result<Duration>` into `Config::duel_time_limit`. Documented in `.env.example` as tests only. |
| D3 | **Plumbing.** `Matchmaker::duel_limit(self, Duration) -> Self` (builder, like `metered`; default `DUEL_TIME_LIMIT`), used in `main.rs`; every match it starts (`launch`: queue pairings, invites, bot matches) gets `Match::duel_limit(Duration)` (builder, default `DUEL_TIME_LIMIT`); `into_rematch` carries it. A match starts each duel with it: `Duel::start(..).limited(limit)` sets the duel's own `limit` field, from which `ends_at`, `time_left`, `fought` and `time_left_at` read (instead of the constant). Practice keeps no limit. The duel view's `time_left_ms` follows, so the client's timer shows the shorter limit. |
| D4 | **The scenario** (one test, two browser contexts, `client/e2e/match.spec.ts`): (1) each page opens `/?e2e`, signs up through Log in → username + password → Sign up, with a unique name per run (`e2e` + 6 random `[a-z0-9]` for A, another for B; password `e2e-password`); (2) both keep the default time control 10+0 and press Enter arena (`#menu-play`); (3) both are paired; the test reads `side()` on each page to know which is White; (4) White clicks e2 then e4; Black d7 then d5; White e4 then d5 (a capture); (5) both see the duel HUD (`#duel-hud` visible); (6) with `DUEL_TIME_LIMIT_SECS=3` the duel ends by timeout after its 3 s countdown and 3 s limit, the defender (Black) winning; (7) back on the board: the Move list (`#moves-list`) has 3 moves, the third `exd5` in a `.lost` cell; (8) White clicks Resign twice (confirm); (9) both see `#gameover`: White's `#gameover-text` starts "You lose", Black's "You win" (both end in the reason, resignation); (10) both press Main menu, open History (`#m-nav [data-item=history]`), see one row, open it, and see one duel: White's row reads `Lost` and `time up`, Black's `Won` and `time up`. Waits are on visible states (Playwright auto-waiting, per-step timeouts ≤ 20 s), never fixed sleeps. |
| D5 | **Where and how it runs.** `client/e2e/match.spec.ts`, `client/playwright.config.ts`, `@playwright/test` in the client's devDependencies, script `npm run e2e` (`playwright test`). Vitest has no config of its own and its default include matches `*.spec.ts`, so `vite.config.ts` gains `test.exclude: [...configDefaults.exclude, "e2e/**"]`. Config: Chromium only; `baseURL` `http://127.0.0.1:3000`; `webServer` runs `../target/debug/server` with `BIND_ADDR=127.0.0.1:3000`, `STATIC_DIR=dist`, `DUEL_TIME_LIMIT_SECS=3`, and `DATABASE_URL`/`REDIS_URL` passed through from the environment (defaults: the `docker compose` ones), `reuseExistingServer: !CI`, health URL `/`; `screenshot: "only-on-failure"`, `trace: "retain-on-failure"`; `retries: CI ? 1 : 0`; one worker; test timeout 120 s. Prerequisites (not run by the config): `cargo build -p server`, `npm run build`. Locally: `docker compose up -d`, `cargo build -p server`, `cd client && npm run build && npm run e2e`. |
| D6 | **CI.** A third job `e2e` in `.github/workflows/ci.yml` (so it runs on pushes to main, PRs, and the production pipeline that calls CI with `workflow_call`, gating the deploy). Services: `postgres:16` and `redis:7` as in the `rust` job. Steps: checkout; Rust toolchain + `Swatinem/rust-cache`; `cargo build -p server`; Node 22 with npm cache; `npm ci`; `npx playwright install --with-deps chromium`; `npm run build`; `npm run e2e` with `CI=true`, `DATABASE_URL`, `REDIS_URL`. On failure, `actions/upload-artifact@v4` uploads `client/test-results/` and `client/playwright-report/` (retention 7 days). Git-ignore those two folders. |
| D7 | **Docs.** CLAUDE.md = AGENTS.md: the e2e command in Commands; `.env.example`: `DUEL_TIME_LIMIT_SECS` (tests only); no glossary or ADR. |

## Expected behaviours (tests)

Server config (`server/src/config.rs` tests):

- S1: `parse_duel_time_limit(None)` and `(Some(""))` → 60 s; `Some("3")` → 3 s; `Some("1")` → 1 s; `Some("60")` → 60 s.
- S2: `Some("0")`, `Some("61")`, `Some("abc")`, `Some("-1")`, `Some("2.5")` → error whose message contains `DUEL_TIME_LIMIT_SECS`.

Duel (`server/src/game/duel/` tests):

- S3: a duel started with `.limited(3 s)` at `t0` ends by timeout at `t0 + countdown + 3 s` (not before), equal health → defender; its `fought` is 3 s; its view's `time_left_ms` is 3000 during the countdown.

Match (`server/src/game/tests.rs`, paused time):

- S4: a match built with `.duel_limit(3 s)`: after a capture, the duel ends with `DuelEnded { reason: Timeout, winner: Defender }` 3 s after the countdown; without the builder the same match is still running at that time (60 s default).
- S5: a rematch of a `.duel_limit(3 s)` match also has 3 s duels.

Matchmaker (`server/src/services/matchmaking.rs` tests):

- S6: a `Matchmaker` built with `.duel_limit(3 s)` pairs two queued seats; their match's duel times out after the countdown + 3 s.

Client (`client/src/game/e2e.test.ts`):

- C1: `e2eEnabled("?e2e")`, `("?e2e=1")`, `("?join=abc&e2e")` → true; `("")`, `("?join=e2e")`, `("?e2ex")` → false.

End to end (`client/e2e/match.spec.ts`): E1 the D4 scenario, all ten steps asserted.

## Edge cases

- Software WebGL is slow: waits are generous (≤ 20 s per step, 120 s test); one CI retry.
- The board camera must not move between projecting and clicking: the test clicks right after reading the point; the camera only moves on drag or a duel's intro/outro, and the test waits for the chess phase (the player cards visible, `#duel-hud` hidden) before clicking.
- Pieces stand on their squares: a click on a square's centre may hit the piece's mesh; `pick` returns that piece's square, the same square.
- Signup limit (5 per IP per hour, #58): two per run; local reruns in the same hour may reach it with Redis up. Locally, flush with `docker compose exec redis redis-cli FLUSHDB` if needed (documented in the spec's header comment).
- A unique name per run keeps reruns against the same database from colliding.

## Files

Server: `server/src/config.rs`, `server/src/main.rs`, `server/src/services/matchmaking.rs`, `server/src/game/mod.rs`, `server/src/game/duel/mod.rs` (+ tests), `.env.example`.
Client: `client/src/game/e2e.ts` (+ test), `client/src/render/scene.ts` (`screenPoint`), `client/src/main.ts` (install the hook), `client/e2e/match.spec.ts`, `client/playwright.config.ts`, `client/package.json` (+ lock), `client/vite.config.ts` (Vitest exclude), `.gitignore`.
CI: `.github/workflows/ci.yml`. Docs: CLAUDE.md = AGENTS.md.

## Slices

1. Config: `parse_duel_time_limit` (S1, S2).
2. Duel: `limited` (S3).
3. Match: `duel_limit`, rematch carries it (S4, S5).
4. Matchmaker: `duel_limit`, `main.rs` wiring (S6).
5. Client hook: `e2eEnabled` (C1), `Scene.screenPoint`, `window.fpsE2E` in `main.ts`.
6. Playwright: dependency, config, the spec (E1), green locally.
7. CI job, `.gitignore`, `.env.example`, docs.

## Review notes (folded in)

- **Vitest**: `vite.config.ts` imports `defineConfig` from `vitest/config` (types the `test` key) and uses its
  `configDefaults.exclude`.
- **Types**: `e2e/*.ts` and `playwright.config.ts` get their own `client/e2e/tsconfig.json` (Playwright types), checked
  by `npm run e2e:types` (`tsc -p e2e --noEmit`), which the CI job runs before the test; `npm run build` is unchanged.
- **WebGL**: the Chromium project launches with `--use-angle=swiftshader` and `--enable-unsafe-swiftshader`; the spec's
  first assertion on each page is that the page's canvas has a WebGL context (`fpsE2E.webgl()` → boolean, part of the
  read-only hook), so a missing GPU fails with a clear message.
- **Locale**: the config pins `locale: "en-US"` (the language comes from the browser, #88).
- **Selectors, D4 step 1**: on the Play page's guest card, fill `#login-user` and `#login-pass`, click `#login-up`
  (Sign up); success = `#m-logout` visible. Step 2: `#menu-play`. Step 7: `#moves-list` is opened if collapsed (click
  `#moves-toggle` when `aria-expanded="false"`); assert `#moves-list li` count 2 (two rows) and `#moves-list .lost` has
  text containing `exd5`. Step 8: two clicks on `#resign` back to back (within `RESIGN_CONFIRM_MS`). Step 9: full
  texts `You lose — resignation` and `You win — resignation`. Step 10: `#gameover-menu`, then
  `#m-nav [data-item=history]`, the first `#history-list li button.row`, then its region's duel list shows `Lost` and
  `time up` (White) / `Won` and `time up` (Black).
- **Points per click**: `squarePoint` is read right before each click, never cached.
- **Duel limit**: `limit` replaces the constant at every use in `duel/mod.rs` (`ends_at`, `time_left`, `fought`,
  `time_left_at`, the resume path). `Duel::practice` and `start_seeded` (bot harness) keep the default 60 s, set in
  the constructor; only `limited` changes it. S4's setup leaves both duelists untouched, so health is equal by
  construction.
- **CI gating**: a flaky e2e blocks the deploy; one CI retry is the accepted mitigation. The job sets `DATABASE_URL` and
  `REDIS_URL` explicitly (its own services).
- **The hook in production**: `?e2e` works for anyone, which is harmless: the hook only reads (positions, side, WebGL).
- **Slices**: 5's `screenPoint` is first exercised by slice 6; slice 6 is split: 6a dependency, config and a spec that
  signs both up and gets them paired; 6b the full scenario.

## As built

- The hook also has `inDuel()` (`match.myId !== undefined`, read-only): `#duel-hud` is not a reliable sign of the duel
  in a page without pointer lock, so the spec polls `inDuel()` for step 5 and for "out of any duel" before each move.
- `Scene.screenPoint` tries the square's centre, then eight points around it, returning the first one that `pick` maps
  back to the square (a nearer piece can hide the centre); `null` if none does.
- `DUEL_COUNTDOWN` is re-exported from `game` for tests only (the matchmaker's S6 measures countdown + limit).
- Locally the whole scenario runs in about 14 s (software WebGL).
