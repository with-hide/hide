// Opens the debugger fuse of one packaged app a test is about to drive, after
// checking that the package carries the shipped fuses (`fuses.mjs`). Playwright
// drives an Electron app through that debugger, which the app ships without.
//
//   node desktop/scripts/open-inspector.mjs <hide.app | hide.exe | hide>
//
// The package lane runs it on its throwaway install, never on what it uploads.
//
// On macOS the flipped app is signed again, ad hoc and without the hardened
// runtime a release is signed under: that runtime loads only libraries of the
// app's own Team ID, which an ad-hoc signature has none of, so an app that kept
// it would abort before its first line.
import { execFileSync } from "node:child_process";
import process from "node:process";
import { applyFuses, assertFuses, DRIVEN_FUSES } from "./fuses.mjs";

const app = process.argv[2];
if (!app || app.startsWith("/Applications/")) throw new Error("usage: open-inspector.mjs <a test's own packaged app>");
await assertFuses(app);
await applyFuses(app, { fuses: DRIVEN_FUSES });
if (process.platform === "darwin") {
  execFileSync("/usr/bin/codesign", ["--force", "--deep", "--sign", "-", "--preserve-metadata=identifier,entitlements", app], { stdio: "inherit" });
}
await assertFuses(app, DRIVEN_FUSES);
