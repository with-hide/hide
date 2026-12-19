// Compiles the macOS on-device live-speech helper (`desktop/native/live-speech/`)
// with the app's identifier and NSSpeechRecognitionUsageDescription embedded
// in its Info.plist (`contracts/app-identity.json`). Shared by `build.mjs`
// (unpackaged dev & desktop e2e) and `package.mjs` (packaged Contents/MacOS).

import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { APP_IDENTITY } from "./app-identity.mjs";

export const LIVE_SPEECH_HELPER = "hide-live-speech";

/** Escapes XML text content for an Info.plist string value. */
function xmlEscape(value) {
  return value.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
}

/**
 * Compiles `desktop/native/live-speech/{LiveTranscript,main}.swift` into
 * `outfile` for macOS `arch` (`arm64` or `x86_64`), embedding an Info.plist
 * with the app's bundle identifier and speech recognition usage sentence.
 */
export function buildLiveSpeechHelper({ root, arch, workDir, outfile }) {
  const nativeDir = path.join(root, "native", "live-speech");
  const sources = [path.join(nativeDir, "LiveTranscript.swift"), path.join(nativeDir, "main.swift")];
  fs.mkdirSync(workDir, { recursive: true });
  fs.mkdirSync(path.dirname(outfile), { recursive: true });
  const plist = path.join(workDir, "Info.plist");
  const usage = APP_IDENTITY.usage.NSSpeechRecognitionUsageDescription;
  if (typeof usage !== "string" || usage.length === 0) {
    throw new Error("contracts/app-identity.json is missing NSSpeechRecognitionUsageDescription");
  }
  fs.writeFileSync(
    plist,
    `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key>
  <string>${xmlEscape(APP_IDENTITY.identifier)}</string>
  <key>CFBundleName</key>
  <string>${LIVE_SPEECH_HELPER}</string>
  <key>NSSpeechRecognitionUsageDescription</key>
  <string>${xmlEscape(usage)}</string>
</dict>
</plist>
`,
  );
  const target = `${arch === "arm64" ? "arm64" : "x86_64"}-apple-macosx11.0`;
  execFileSync(
    "/usr/bin/xcrun",
    [
      "swiftc",
      "-O",
      ...sources,
      "-target",
      target,
      "-framework",
      "Speech",
      "-framework",
      "AVFoundation",
      "-o",
      outfile,
      "-Xlinker",
      "-sectcreate",
      "-Xlinker",
      "__TEXT",
      "-Xlinker",
      "__info_plist",
      "-Xlinker",
      plist,
    ],
    { stdio: "inherit" },
  );
  return outfile;
}
