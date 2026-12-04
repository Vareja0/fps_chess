import { configDefaults, defineConfig } from "vitest/config";

// Dev server proxies /ws to the Rust server so the client can use a
// same-origin WebSocket URL in every environment. `API_TARGET` points it at
// another host (the `dev` compose profile sets `server-dev:3000`).
const api = process.env.API_TARGET ?? "localhost:3000";

export default defineConfig({
  build: {
    rollupOptions: {
      output: {
        // three.js in its own chunk: unchanged between deploys, so it stays
        // cached (plan render-performance D4).
        manualChunks: (id) => (id.includes("node_modules/three/") ? "vendor-three" : undefined),
      },
    },
  },
  // The Playwright spec in e2e/ is not a Vitest test (plan e2e-smoke D5).
  test: { exclude: [...configDefaults.exclude, "e2e/**"] },
  server: {
    port: 5173,
    proxy: {
      "/ws": { target: `ws://${api}`, ws: true },
      "/health": `http://${api}`,
      "/api": `http://${api}`,
    },
  },
});
