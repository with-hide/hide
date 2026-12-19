// Compiles macOS Swift helpers (`hide-notification-status`, `hide-live-speech`)
// with their embedded Info.plist (`contracts/app-identity.json`), checks that
// embedded plist on packaged binaries, and runs `LiveTranscriptTests.swift`.

import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { APP_IDENTITY } from "./app-identity.mjs";

export const NOTIFICATION_HELPER = "hide-notification-status";
export const LIVE_SPEECH_HELPER = "hide-live-speech";

const xmlEscape = (value) => value.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");

/** Compiles one macOS Swift helper with CFBundleIdentifier, CFBundleName, and any `extraPlist` entries embedded. */
export function buildSwiftHelper({ name, sources, frameworks = [], extraPlist = {}, arch, workDir, outfile }) {
  fs.rmSync(workDir, { recursive: true, force: true });
  fs.mkdirSync(workDir, { recursive: true });
  fs.mkdirSync(path.dirname(outfile), { recursive: true });
  const plist = path.join(workDir, "Info.plist");
  const entries = [["CFBundleIdentifier", APP_IDENTITY.identifier], ["CFBundleName", name], ...Object.entries(extraPlist)]
    .map(([key, value]) => `  <key>${xmlEscape(key)}</key>\n  <string>${xmlEscape(value)}</string>`)
    .join("\n");
  fs.writeFileSync(
    plist,
    `<?xml version="1.0" encoding="UTF-8"?>\n<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">\n<plist version="1.0">\n<dict>\n${entries}\n</dict>\n</plist>\n`,
  );
  const target = `${arch === "arm64" ? "arm64" : "x86_64"}-apple-macosx11.0`;
  const fw = frameworks.flatMap((name) => ["-framework", name]);
  execFileSync(
    "/usr/bin/xcrun",
    ["swiftc", "-O", ...sources, "-target", target, ...fw, "-o", outfile, "-Xlinker", "-sectcreate", "-Xlinker", "__TEXT", "-Xlinker", "__info_plist", "-Xlinker", plist],
    { stdio: "inherit" },
  );
  return outfile;
}

export function buildNotificationHelper({ root, arch, workDir, outfile }) {
  return buildSwiftHelper({ name: NOTIFICATION_HELPER, sources: [path.join(root, "native", "notification-status", "main.swift")], arch, workDir, outfile });
}

export function buildLiveSpeechHelper({ root, arch, workDir, outfile }) {
  const usage = APP_IDENTITY.usage.NSSpeechRecognitionUsageDescription;
  if (typeof usage !== "string" || usage.length === 0) throw new Error("contracts/app-identity.json is missing NSSpeechRecognitionUsageDescription");
  const nativeDir = path.join(root, "native", "live-speech");
  return buildSwiftHelper({
    name: LIVE_SPEECH_HELPER,
    sources: [path.join(nativeDir, "LiveTranscript.swift"), path.join(nativeDir, "main.swift")],
    frameworks: ["Speech", "AVFoundation"],
    extraPlist: { NSSpeechRecognitionUsageDescription: usage },
    arch,
    workDir,
    outfile,
  });
}

/** Throws unless the binary's embedded `__TEXT,__info_plist` section carries every key/value in `expected`. */
export function assertHelperEmbeddedPlist(binary, expected) {
  const load = execFileSync("/usr/bin/otool", ["-l", binary], { encoding: "utf8" });
  const match = /sectname __info_plist\s+segname __TEXT[\s\S]*?size 0x([0-9a-f]+)\s+offset (\d+)/.exec(load);
  if (!match) throw new Error(`${path.basename(binary)} has no embedded __TEXT,__info_plist section`);
  const bytes = fs.readFileSync(binary).subarray(Number.parseInt(match[2], 10), Number.parseInt(match[2], 10) + Number.parseInt(match[1], 16));
  const plist = JSON.parse(execFileSync("/usr/bin/plutil", ["-convert", "json", "-o", "-", "--", "-"], { input: bytes, encoding: "utf8" }));
  for (const [key, value] of Object.entries(expected)) {
    if (plist[key] !== value) throw new Error(`${path.basename(binary)}'s embedded __info_plist has ${key}=${JSON.stringify(plist[key])} (expected ${JSON.stringify(value)})`);
  }
}

export function runLiveSpeechSwiftTests(root) {
  if (process.platform !== "darwin") {
    console.log("skipping macOS Swift helper tests on non-macOS host");
    return;
  }
  const nativeDir = path.join(root, "native", "live-speech");
  const workDir = fs.mkdtempSync(path.join(os.tmpdir(), "hide-live-speech-tests-"));
  const binary = path.join(workDir, "live-transcript-tests");
  try {
    execFileSync("/usr/bin/xcrun", ["swiftc", "-O", path.join(nativeDir, "LiveTranscript.swift"), path.join(nativeDir, "LiveTranscriptTests.swift"), "-o", binary], { stdio: "inherit" });
    execFileSync(binary, [], { stdio: "inherit" });
  } finally {
    fs.rmSync(workDir, { recursive: true, force: true });
  }
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url) && process.argv.includes("--test")) {
  runLiveSpeechSwiftTests(path.resolve(path.dirname(fileURLToPath(import.meta.url)), ".."));
}
