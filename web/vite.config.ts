import path from "node:path";
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import type { Plugin } from "vite";
import { defineConfig } from "vitest/config";
import { WEBGL_ADDON_MODULE, fixWebglAtlasSlots } from "./src/webglAtlasSlots";

const hided = process.env.HIDED_ORIGIN ?? "http://127.0.0.1:9876";

// Rewrites the WebGL addon as it is bundled; src/webglAtlasSlots.ts says why.
const webglAtlasSlots: Plugin = {
  name: "hide-webgl-atlas-slots",
  enforce: "pre",
  transform(code, id) {
    return WEBGL_ADDON_MODULE.test(id.split("?")[0]!) ? { code: fixWebglAtlasSlots(code), map: null } : null;
  },
};

export default defineConfig({
  plugins: [webglAtlasSlots, react(), tailwindcss()],
  // The dev server's prebundle would hand the addon to esbuild past the
  // plugin above; the addon is one self-contained module, so it needs none.
  optimizeDeps: { exclude: ["@xterm/addon-webgl"] },
  // The desktop shell alone: the phone app is its own build (`phone.config.ts`),
  // which reads `public/m/` as its sources, so nothing of it lands in `dist/`.
  publicDir: false,
  server: {
    host: "127.0.0.1",
    port: 5173,
    proxy: {
      "/ws": { target: hided, ws: true },
      "/health": hided,
    },
  },
  test: {
    // Outside CI a unit run leaves most processors to the person at the computer;
    // a caller's `--maxWorkers` still wins (docs/build/entrypoints.md).
    maxWorkers: process.env.CI ? undefined : "25%",
    environment: "node",
    // The WebGL addon's own CellColorResolver is imported from source in one
    // test (src/terminalBellLines.selection.test.ts), and it names xterm's
    // internal modules by these two roots.
    alias: [
      { find: /^(browser|common)\//, replacement: `${path.resolve("node_modules/@xterm/xterm/src")}/$1/` },
    ],
    reporters: ["default", "./e2e/unit-failure-reporter.ts"],
    globalSetup: ["./e2e/unit-node-binary.ts"],
    include: ["src/**/*.test.{ts,tsx}", "scripts/**/*.test.mjs", "e2e/platform-program.unit.ts", "e2e/bounded-child.unit.ts", "e2e/close-order.unit.ts", "e2e/browser-launch.unit.ts", "e2e/hided-control.unit.ts", "e2e/pane-holders.unit.ts"],
  },
});
