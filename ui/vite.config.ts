import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vite";

// `--mode mock` (bun run dev:mock) loads .env.mock and serves the sample
// video from mock-public/. The Tauri build has no public folder.
export default defineConfig(({ mode }) => ({
  plugins: [svelte()],
  clearScreen: false,
  publicDir: mode === "mock" ? "mock-public" : false,
  server: {
    port: 1420,
    strictPort: true,
    host: "127.0.0.1",
  },
  envPrefix: ["VITE_", "TAURI_ENV_"],
  build: {
    target: "es2022",
    minify: !process.env.TAURI_ENV_DEBUG,
    sourcemap: Boolean(process.env.TAURI_ENV_DEBUG),
  },
}));
