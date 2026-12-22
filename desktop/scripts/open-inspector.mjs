// Opens the debugger fuse of one packaged app a test is about to drive, after
// checking that the package carries the shipped fuses (`fuses.mjs`). Playwright
// drives an Electron app through that debugger, which the app ships without.
//
//   node desktop/scripts/open-inspector.mjs <hide.app | hide.exe | hide>
//
// The package lane runs it on its throwaway install, never on what it uploads.
import process from "node:process";
import { applyFuses, assertFuses, DRIVEN_FUSES } from "./fuses.mjs";

const app = process.argv[2];
if (!app || app.startsWith("/Applications/")) throw new Error("usage: open-inspector.mjs <a test's own packaged app>");
await assertFuses(app);
await applyFuses(app, { fuses: DRIVEN_FUSES, adHocSign: process.platform === "darwin" });
await assertFuses(app, DRIVEN_FUSES);
