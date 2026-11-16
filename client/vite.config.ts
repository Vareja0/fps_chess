import { defineConfig } from "vite";

// Dev server proxies /ws to the Rust server so the client can use a
// same-origin WebSocket URL in every environment.
export default defineConfig({
  server: {
    port: 5173,
    proxy: {
      "/ws": { target: "ws://localhost:3000", ws: true },
      "/health": "http://localhost:3000",
      "/api": "http://localhost:3000",
    },
  },
});
