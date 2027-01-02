import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  // The fonts live beside the Rust code.
  server: { port: 47900, strictPort: true, fs: { allow: [".."] } },
  // WebView2 updates itself; WebKitGTK on Linux is the older of the two.
  build: { target: ["chrome111", "safari16.4"], assetsInlineLimit: 0, chunkSizeWarningLimit: 900 },
  test: { include: ["src/**/*.test.ts"] },
});
