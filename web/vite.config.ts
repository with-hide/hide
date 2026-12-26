import { readdirSync } from "node:fs";
import path from "node:path";
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import type { Plugin } from "vite";
import { defineConfig } from "vitest/config";
import UnitSequencer from "./e2e/unit-sequencer";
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

const FILE_ICONS = "node_modules/material-icon-theme/icons";
const FILE_ICONS_GLOB = /import\.meta\.glob<string>\("\.\.\/node_modules\/material-icon-theme\/icons\/\*\.svg", \{[^}]*\}\)/;

// The unit suite alone: a test file reads each module it imports from vitest's one main process, and `src/fileIcons.ts`, which 6 of
// 10 test files reach, names 1252 pictures of a module each. Here they are one object of the same names and addresses.
const fileIconsAsOneModule: Plugin = {
  name: "hide-file-icons-as-one-module",
  enforce: "pre",
  apply: () => Boolean(process.env.VITEST),
  transform(code, id) {
    if (!id.endsWith("/src/fileIcons.ts")) return null;
    if (!FILE_ICONS_GLOB.test(code)) throw new Error("src/fileIcons.ts no longer names its pictures as vite.config.ts reads them");
    const pictures = Object.fromEntries(readdirSync(FILE_ICONS).filter((name) => name.endsWith(".svg")).map((name) => [`../${FILE_ICONS}/${name}`, `/${FILE_ICONS}/${name}`]));
    return { code: code.replace(FILE_ICONS_GLOB, () => JSON.stringify(pictures)), map: null };
  },
};

export default defineConfig({
  plugins: [webglAtlasSlots, fileIconsAsOneModule, react(), tailwindcss()],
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
    // Each test file has a thread of its own rather than a process: a file reads hundreds of modules from vitest's main one, which
    // a thread is handed for about a quarter less time than a process.
    pool: "threads",
    // The WebGL addon's own CellColorResolver is imported from source in one
    // test (src/terminalBellLines.selection.test.ts), and it names xterm's
    // internal modules by these two roots.
    alias: [
      { find: /^(browser|common)\//, replacement: `${path.resolve("node_modules/@xterm/xterm/src")}/$1/` },
    ],
    reporters: ["default", "./e2e/unit-failure-reporter.ts"],
    runner: "./e2e/unit-runner.ts",
    sequence: { sequencer: UnitSequencer },
    include: ["src/**/*.test.{ts,tsx}", "scripts/**/*.test.mjs", "e2e/platform-program.unit.ts", "e2e/bounded-child.unit.ts", "e2e/close-order.unit.ts", "e2e/browser-launch.unit.ts", "e2e/hided-control.unit.ts", "e2e/unit-runner.unit.ts", "e2e/unit-sequencer.unit.ts", "e2e/pane-holders.unit.ts"],
  },
});
