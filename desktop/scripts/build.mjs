// Bundles the main process and the preload into dist/, and copies the status
// page with the generated design tokens it is styled from. The tokens file is
// written for Tailwind: its `@theme` blocks, which a plain page drops, become
// `:root` blocks here, so the status page reads the same names the web shell
// does. The window's background is the dark theme's `--background` (the web
// shell's default theme) and the taskbar overlay's dot its `--warning`, read
// here so no color is written into the host.

import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { build } from "esbuild";
import { copyTree } from "./copy-tree.mjs";
import { LIVE_SPEECH_HELPER, buildLiveSpeechHelper } from "./macos-helpers.mjs";
import { resolve } from "../../scripts/check-token-contrast.mjs";
import { readTokens } from "../../scripts/gen-tokens.mjs";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const dist = path.join(root, "dist");
const tokens = path.resolve(root, "..", "web", "src", "tokens.css");

const tokenCss = fs.readFileSync(tokens, "utf8");
// The two colors the host draws itself are read from design/tokens.json through
// the token resolver, never parsed out of the generated CSS, where a color may
// be a var() of a palette step.
const tokenValues = readTokens(path.resolve(root, ".."));
// The window's color before the page paints: Hide Dark, the default the page
// opens in (hide-color-theme D-13); the host cannot read the stored choice
// before it attaches to the core.
const background = resolve(tokenValues, "--background", "hide", "dark").toLowerCase();
// The Windows taskbar overlay's dot, in the color the shell's Needs You marks wear.
const warning = resolve(tokenValues, "--warning", "neutral", "dark").toLowerCase();
const themeBlocks = /@theme(?:\s+(?:static|inline))?\s*\{/g;
if (!themeBlocks.test(tokenCss)) throw new Error(`${tokens} has no @theme block; the status page expects Tailwind v4 tokens`);

fs.rmSync(dist, { recursive: true, force: true });
const common = {
  bundle: true,
  platform: "node",
  format: "cjs",
  target: "node22",
  external: ["electron"],
  sourcemap: "linked",
  logLevel: "warning",
};
await build({ ...common, entryPoints: [path.join(root, "src/main/index.ts")], outfile: path.join(dist, "main.js"), define: { __HIDE_BACKGROUND__: JSON.stringify(background), __HIDE_WARNING__: JSON.stringify(warning) } });
await build({ ...common, entryPoints: [path.join(root, "src/preload/index.ts")], outfile: path.join(dist, "preload.js") });
// Another machine's Hide screen gets a preload of its own, which carries its bridge and nothing of the shell's.
await build({ ...common, entryPoints: [path.join(root, "src/preload/remote.ts")], outfile: path.join(dist, "remote-preload.js") });
// Ask with a hotkey: the small window's bridge and the pick overlay's, each carrying only its own channels.
await build({ ...common, entryPoints: [path.join(root, "src/preload/ask.ts")], outfile: path.join(dist, "ask-preload.js") });
await build({ ...common, entryPoints: [path.join(root, "src/preload/pick.ts")], outfile: path.join(dist, "pick-preload.js") });
await build({ ...common, entryPoints: [path.join(root, "src/preload/deskHide.ts")], outfile: path.join(dist, "desk-hide-preload.js") });
// The screen mini (mission-156 takeover): its own bridge, nothing else.
await build({ ...common, entryPoints: [path.join(root, "src/preload/mini.ts")], outfile: path.join(dist, "mini-preload.js") });

// macOS: what keeps a press on Hide's small windows from bringing Hide in front (`src/main/keepBehind.ts`), a Node-API
// module compiled against the headers of the Node that runs this build, which Electron's Node-API matches, and the
// on-device live-speech helper (`native/live-speech/`, docs/ui-behavior/voice-input.md). A failed compile stops the
// build; nothing is shipped in its place.
if (process.platform === "darwin") {
  const headers = path.join(path.dirname(process.execPath), "..", "include", "node");
  if (!fs.existsSync(path.join(headers, "node_api.h"))) throw new Error(`no Node-API headers at ${headers}: build with a Node that ships its headers`);
  const target = `${process.arch === "arm64" ? "arm64" : "x86_64"}-apple-macosx11.0`;
  execFileSync("/usr/bin/xcrun", ["clang", "-bundle", "-undefined", "dynamic_lookup", "-fobjc-arc", "-O2", "-Wall", "-Werror", "-framework", "AppKit", "-I", headers, "-target", target, path.join(root, "native", "window-activation", "window.m"), "-o", path.join(dist, "hide-window.node")], { stdio: "inherit" });
  buildLiveSpeechHelper({ root, arch: process.arch, workDir: path.join(dist, ".live-speech-work"), outfile: path.join(dist, LIVE_SPEECH_HELPER) });
  fs.rmSync(path.join(dist, ".live-speech-work"), { recursive: true, force: true });
}

copyTree(path.join(root, "static"), path.join(dist, "static"));
// JSON is embedded in the local script: file: needs neither fetch nor a relaxed CSP.
await build({ entryPoints: [path.join(root, "static/status.js")], outfile: path.join(dist, "static/status.js"), bundle: true, platform: "browser", format: "iife", target: "chrome144", minify: true, legalComments: "eof" });
fs.rmSync(path.join(dist, "static/owl-motion.js"));
// The startup owl is the site's canonical pose, copied rather than kept twice.
for (const file of ["owl-blink.svg", "owl-blink-still.svg"]) fs.copyFileSync(path.join(root, "../site/public/assets/owls", file), path.join(dist, "static", file));
// The pick overlay's face is the site's own mark, copied as the owl is.
fs.copyFileSync(path.join(root, "../site/public/assets/hide-icon.svg"), path.join(dist, "static", "hide-icon.svg"));
// The desk Hide draws the same mark inline, so its eyes (the mark's `#i7` and `#i8`) can blink and look about.
const deskHide = path.join(dist, "static", "desk-hide.html");
const owlMark = fs.readFileSync(path.join(root, "../site/public/assets/hide-icon.svg"), "utf8").replace("<svg ", '<svg id="owl" aria-hidden="true" ');
const deskPage = fs.readFileSync(deskHide, "utf8");
if (!deskPage.includes("<!-- hide-owl -->")) throw new Error("desk-hide.html has no place for the owl");
fs.writeFileSync(deskHide, deskPage.replace("<!-- hide-owl -->", owlMark));
// The tray icon on Windows and Linux (`src/main/tray.ts`) is the app's own picture.
fs.copyFileSync(path.join(root, "resources", "hide-icon-1024.png"), path.join(dist, "static", "tray.png"));
fs.writeFileSync(path.join(dist, "static", "tokens.css"), tokenCss.replace(themeBlocks, ":root {"));
