// Packages the release app for the system this runs on: the Electron host
// with the release daemon, the hide CLI, the hook helper and the pane holder
// in its resources folder (the Electron release app PRD, D-03),
// wrapped in that system's installers and the files its updater reads
// (installers.mjs; PRD auto-update D-08, D-35), each installer beside a
// SHA-256 checksum, all in desktop/out/release.
//
// macOS builds hide.app, with the notification permission helper compiled
// into Contents/MacOS, ad-hoc signed, signed with the HIDE_SIGN_IDENTITY
// certificate, or signed with the Developer ID certificate and notarized when
// HIDE_MACOS_SIGNING asks for it (macos-signing.mjs), as a dmg and the zip the updater installs. Windows x64
// builds an unsigned per-user installer and Linux x64 an unsigned deb and rpm
// (operator decision 2026-10-03, PRD auto-update D-07: no paid signing outside
// macOS). Each is built on its own system, because the release binaries come from that
// system's cargo build. No package carries or publishes a device kit (see
// below).
//
// `package.mjs compile` stops after the web shell and the release binaries,
// recording them in desktop/out/release-binaries.json, and `package.mjs
// assemble` packages exactly those binaries, so package.yml's Mac lane builds
// them in one job while the device helpers build and assembles the app in
// another once both are done. Without a phase one run does both.
//
// The CLI finds `hided` beside its own file and the daemon offers its own
// program to a device, which runs it as `hided node serve`, so all of them
// ship flat in the resources
// folder. A binary that is missing or cannot run stops the build here, by
// name, before any app exists (B12); nothing is substituted.

import { execFileSync, spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { packager } from "@electron/packager";
import { applyFuses, assertFuses } from "./fuses.mjs";
import { APP_ID, buildInstallers } from "./installers.mjs";
import { assertNotarized, developerIdOptions, macosSigning, notarizeApp } from "./macos-signing.mjs";
import { APP_IDENTITY, SIGNED_AS_APP, identityDrift } from "./app-identity.mjs";
import { LIVE_SPEECH_HELPER, buildLiveSpeechHelper } from "./live-speech.mjs";
import { orderOnMain, resolveVersion } from "./build-identity.mjs";
import { DEVICE_BUNDLE_MANIFEST, DEVICE_KITS } from "./device-helpers.mjs";
import { checkReleaseBinaries, recordReleaseBinaries, RELEASE_PROGRAMS } from "./release-binaries.mjs";
import { fetchAgentDesktop, pinnedTarget } from "./agent-desktop.mjs";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const repo = path.resolve(root, "..");
const out = path.join(root, "out");
const resources = path.join(root, "resources");

/** Runs a tool in the repository; its stdout is the answer, unless `stdio` shows it instead. */
const run = (file, args, options = {}) => execFileSync(file, args, { cwd: repo, stdio: ["ignore", "pipe", "inherit"], encoding: "utf8", ...options })?.trim() ?? "";

// Windows starts pnpm's `.cmd` shim only through a shell; the arguments here
// are fixed words, so the shell has nothing to reinterpret.
const pnpm = (args) => run("pnpm", args, { stdio: "inherit", shell: process.platform === "win32" });

/**
 * What differs per system. `arch` is the one architecture a package for that
 * system is built for, so another machine is refused rather than given
 * binaries it cannot run.
 */
const SYSTEMS = {
  darwin: { label: "macos", arch: "arm64" },
  win32: { label: "windows", arch: "x64" },
  linux: { label: "linux", arch: "x64" },
};

const platform = process.platform;
const system = SYSTEMS[platform];
if (!system) throw new Error(`hide has no package for ${platform}`);
const arch = process.arch;
if (arch !== system.arch) throw new Error(`hide packages ${system.label} ${system.arch} only, and this machine is ${arch}`);
const exe = platform === "win32" ? ".exe" : "";
const [phase = "both", ...extraArguments] = process.argv.slice(2);
if (!["both", "compile", "assemble"].includes(phase) || extraArguments.length > 0) throw new Error("usage: package.mjs [compile|assemble]");
const version = resolveVersion();
// Read before the build, so a release missing a signing secret fails in
// seconds rather than after it.
const signing = platform === "darwin" ? macosSigning(process.env) : null;
if (signing) console.log(`macos_signing=${signing.mode}${signing.mode === "adhoc" ? "" : ` identity=${signing.identity}`}`);

// A failed run leaves no app or installer behind, stale or otherwise (B12).
const packaged = path.join(out, `hide-${platform}-${arch}`);
const release = path.join(out, "release");
fs.rmSync(packaged, { recursive: true, force: true });
fs.rmSync(release, { recursive: true, force: true });
fs.mkdirSync(out, { recursive: true });
const binariesRecord = path.join(out, "release-binaries.json");
if (phase !== "assemble") fs.rmSync(binariesRecord, { force: true });

// The binaries report the version the app ships and the commit it was built
// from (`hide version`); a package that cannot name its commit is refused.
const commit = run("git", ["rev-parse", "HEAD"]);
if (!/^[0-9a-f]{40}$/.test(commit)) throw new Error(`the package's commit could not be read (got '${commit}')`);
// Optional CI-only source identity, supplied by package.yml when its caller
// requires this source's verify web build before accepting the packages.
// No value means a standalone build, including CI callers without that gate.
if (phase !== "assemble") {
  const typechecked = process.env.HIDE_WEB_TYPECHECKED_SHA;
  if (typechecked) {
    if (process.env.GITHUB_ACTIONS !== "true" || typechecked !== commit) {
      throw new Error("HIDE_WEB_TYPECHECKED_SHA requires GitHub Actions and the package checkout's exact commit");
    }
    // The commit binds the lockfile and source only while the checkout is clean.
    if (run("git", ["status", "--porcelain", "--untracked-files=normal", "--", "web", "pnpm-lock.yaml", "pnpm-workspace.yaml"])) {
      throw new Error("cannot delegate the web typecheck with changed web inputs or lockfile");
    }
    console.log(`Web typecheck delegated to verify for ${commit}; acceptance requires that gate to pass. Building with Vite only.`);
    pnpm(["--dir", "web", "bundle"]);
  } else {
    pnpm(["--dir", "web", "build"]);
  }
}
// Release hided embeds web/dist, so compile builds the shell before cargo;
// the wrapper keeps native release output in this worktree.
// Its place in main's history orders two builds of one release, so a newer
// screen updates its core (hided/src/build_order.rs): the first-parent count
// of the last commit it shares with main, so a branch's own commits never
// order it past a later main build. A shallow checkout cannot count it and
// names it in HIDE_BUILD_ORDER, or is refused.
const order = process.env.HIDE_BUILD_ORDER || orderOnMain();
if (!/^[0-9]+$/.test(order)) throw new Error(`the package's build order could not be read (got '${order}')`);
// No app carries a device kit or its manifest, and no package publishes one:
// a core of any system fetches the manifest from its own release and the
// kits it names (with-hide/hide-private#501 decision 1,
// hide-node/src/ssh/kit/), which the release candidate makes and the private
// publisher places beside the installers (docs/BUILD.md, Device helper
// release bundles).
const cargoRelease = path.join(repo, "target", "release");
const releaseBinaries = RELEASE_PROGRAMS.map((name) => `${name}${exe}`);
if (phase === "assemble") {
  checkReleaseBinaries(binariesRecord, cargoRelease, releaseBinaries, { commit, version, order });
} else {
  run("bash", ["scripts/verify-cargo.sh", "release"], { stdio: "inherit", env: { ...process.env, HIDE_VERSION: version, HIDE_COMMIT: commit, HIDE_BUILD_ORDER: order } });
}
if (phase === "compile") {
  recordReleaseBinaries(binariesRecord, cargoRelease, releaseBinaries, { commit, version, order });
  process.exit(0);
}
const shipped = releaseBinaries.map((name) => [name, path.join(cargoRelease, name)]);
const missing = shipped.filter(([, source]) => {
  try {
    fs.accessSync(source, fs.constants.X_OK);
    return !fs.statSync(source).isFile();
  } catch {
    return true;
  }
});
if (missing.length > 0) {
  throw new Error(`cannot package hide: not an executable file: ${missing.map(([name, source]) => `${name} (${source})`).join(", ")}`);
}

// Staged under out/ so a name inside the package can differ from the build's.
const staged = path.join(out, "resources");
fs.rmSync(staged, { recursive: true, force: true });
fs.mkdirSync(staged, { recursive: true });
const extraResource = shipped.map(([name, source]) => {
  const target = path.join(staged, name);
  fs.copyFileSync(source, target);
  fs.chmodSync(target, 0o755);
  return target;
});
// A Windows holder runs its pane only on the pinned ConPTY runtime, which the
// node finds in `holder-conpty` beside its program (hide_kit::holders::
// CONPTY_SOURCE). The fetch refuses a package or a file of any digest other than
// contracts/conpty.json's, which fails the package.
const HOLDER_CONPTY = "holder-conpty";
if (platform === "win32") {
  const target = path.join(staged, HOLDER_CONPTY);
  run("python", ["scripts/fetch-conpty.py", "--out", target], { stdio: ["ignore", "pipe", "inherit"] });
  extraResource.push(target);
}
// Ask with a hotkey reads the screen with agent-desktop, which the app runs
// from its resources folder (desktop/src/main/ask/agentDesktop.ts). The fetch
// refuses an archive or a file of any digest other than
// contracts/agent-desktop.json's, which fails the package; Linux has none this
// round, so its package carries no reader and the hotkey is not offered there.
const READER_TARGET = `${platform}-${arch}`;
const readerContract = JSON.parse(fs.readFileSync(path.join(repo, "contracts", "agent-desktop.json"), "utf8"));
const readerFiles = platform === "linux" ? [] : Object.keys(pinnedTarget(readerContract, READER_TARGET).files);
if (readerFiles.length > 0) {
  const fetched = await fetchAgentDesktop(READER_TARGET, path.join(out, "agent-desktop"));
  for (const name of readerFiles) {
    const target = path.join(staged, name);
    fs.copyFileSync(path.join(fetched, name), target);
    fs.chmodSync(target, 0o755);
    extraResource.push(target);
  }
}
const notices = path.join(resources, "THIRD_PARTY_NOTICES");
if (!fs.existsSync(notices)) throw new Error(`third-party notices are missing: ${notices}`);
extraResource.push(notices);
// The updater's own settings, which electron-builder writes only when it packs the app itself.
extraResource.push(path.join(resources, "app-update.yml"));

const APP_BUNDLE_ID = APP_ID;

/**
 * What macOS shows when Hide first reaches another machine on the same
 * network. The contract states it, because a core that runs outside the app
 * shows the same sentence from the identity file beside it.
 */
const LOCAL_NETWORK_REASON = APP_IDENTITY.usage.NSLocalNetworkUsageDescription;

/**
 * What macOS shows the first time the operator dictates (docs/ui-behavior/voice-input.md): why Hide listens, in place
 * of Electron's own sentence, which names no reason. The contract states it, as the local network one.
 */
const MICROPHONE_REASON = APP_IDENTITY.usage.NSMicrophoneUsageDescription;

/**
 * What macOS shows the first time on-device live dictation words ask for Apple Speech recognition
 * (docs/ui-behavior/voice-input.md). The contract states it, as the microphone and local network ones.
 */
const SPEECH_RECOGNITION_REASON = APP_IDENTITY.usage.NSSpeechRecognitionUsageDescription;

/**
 * macOS's notification permission helper (PRD first-run-onboarding D-12):
 * one Swift file compiled for this machine's architecture, with the app's
 * identifier embedded as its Info.plist, since macOS keys notification
 * settings to it. A failed compile stops the package; nothing is shipped in
 * its place.
 */
function buildNotificationHelper() {
  const source = path.join(root, "native", "notification-status", "main.swift");
  const work = path.join(out, "notification-status");
  fs.rmSync(work, { recursive: true, force: true });
  fs.mkdirSync(work, { recursive: true });
  const plist = path.join(work, "Info.plist");
  fs.writeFileSync(
    plist,
    `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key>
  <string>${APP_BUNDLE_ID}</string>
  <key>CFBundleName</key>
  <string>hide-notification-status</string>
</dict>
</plist>
`,
  );
  const binary = path.join(work, "hide-notification-status");
  run("/usr/bin/xcrun", ["swiftc", "-O", source, "-target", `${system.arch}-apple-macosx11.0`, "-o", binary, "-Xlinker", "-sectcreate", "-Xlinker", "__TEXT", "-Xlinker", "__info_plist", "-Xlinker", plist], { stdio: "inherit" });
  return binary;
}
const notificationHelper = platform === "darwin" ? buildNotificationHelper() : null;
const liveSpeechHelper = platform === "darwin"
  ? buildLiveSpeechHelper({ root, arch: system.arch, workDir: path.join(out, "live-speech"), outfile: path.join(out, "live-speech", LIVE_SPEECH_HELPER) })
  : null;
const macosHelpers = [notificationHelper, liveSpeechHelper].filter(Boolean);

const [outputDir] = await packager({
  dir: root,
  out,
  name: "hide",
  appBundleId: APP_BUNDLE_ID,
  appVersion: version,
  // macOS's CFBundleVersion and Windows' file version must be dotted
  // integers; the numeric prefix is that.
  buildVersion: /^[0-9.]+/.exec(version)[0],
  // No extension: the packager takes hide.icns on macOS and hide.ico on
  // Windows; a Linux executable carries no icon.
  icon: path.join(resources, "hide"),
  platform,
  arch,
  overwrite: true,
  // macOS shows this once, when the operator first shares this Mac or adds
  // a device, and without the key blocks every path to an address on the
  // same network, so two Macs on one Wi-Fi would connect only through the
  // relay (PRD device-connect-iroh D-83).
  extendInfo: {
    NSLocalNetworkUsageDescription: LOCAL_NETWORK_REASON,
    NSMicrophoneUsageDescription: MICROPHONE_REASON,
    NSSpeechRecognitionUsageDescription: SPEECH_RECOGNITION_REASON,
  },
  // The packager's own default (native modules unpacked), plus the status page: with the shipped
  // fuses `loadFile` cannot read a file inside the archive (`src/main/statusPage.ts`).
  asar: { unpack: "**/{.**,**}/**/*.node", unpackDir: "dist/static" },
  prune: true,
  extraResource,
  // Only the bundles and the status page ship inside app.asar; the dev copy of the live-speech helper stays out,
  // because its signed bundle copy lives in Contents/MacOS beside the app executable.
  ignore: (file) => (file !== "" && file !== "/package.json" && !file.startsWith("/dist")) || file === `/dist/${LIVE_SPEECH_HELPER}`,
  // The app reads its version from its own package.json (Electron's
  // `app.getVersion()`), and the updater compares releases with it, so the
  // copy that ships names the release rather than the workspace's 0.1.0.
  afterCopy: [
    async ({ buildPath }) => {
      const manifest = path.join(buildPath, "package.json");
      const metadata = JSON.parse(fs.readFileSync(manifest, "utf8"));
      fs.writeFileSync(manifest, `${JSON.stringify({ ...metadata, version }, null, 2)}\n`);
    },
  ],
  // The helper goes beside the app's executable, where the host looks for it
  // and where macOS resolves its bundle, before the packager signs anything.
  // It is signed under the app's identifier here, since macOS keys
  // notification settings to it, so it is already signed when a Developer ID
  // signature seals the bundle around it, and that signature replaces this one.
  afterCopyExtraResources: [
    // The fuses first, before anything signs the bundle: flipping one changes the binary.
    async ({ buildPath }) => {
      await applyFuses(platform === "darwin" ? path.join(buildPath, "hide.app") : path.join(buildPath, platform === "win32" ? "hide.exe" : "hide"), { adHocSign: platform === "darwin" });
    },
    ...(macosHelpers.length > 0
    ? [
        async ({ buildPath }) => {
          for (const helper of macosHelpers) {
            const target = path.join(buildPath, "hide.app", "Contents", "MacOS", path.basename(helper));
            fs.copyFileSync(helper, target);
            fs.chmodSync(target, 0o755);
            run("/usr/bin/codesign", ["--force", "--sign", "-", "--identifier", APP_BUNDLE_ID, "--timestamp=none", target], { stdio: "inherit" });
          }
        },
      ]
    : []),
  ],
  ...(signing && signing.mode !== "adhoc"
    ? developerIdOptions(signing, [...shipped.map(([name]) => name), ...readerFiles], path.join(resources, "entitlements"),
        Object.fromEntries(macosHelpers.map((helper) => [path.basename(helper), APP_BUNDLE_ID])), Object.fromEntries(SIGNED_AS_APP.map((name) => [name, APP_BUNDLE_ID])))
    : {}),
});

// The packager answers with the per-platform directory. On macOS the bundle
// is inside it and is what ships; elsewhere the directory itself ships, with
// the Electron executable at its top and the resources folder beside it.
const bundle = platform === "darwin" ? path.join(outputDir, "hide.app") : outputDir;
// What ships has the fuses, read back from the built app rather than trusted from the hook.
await assertFuses(platform === "darwin" ? bundle : path.join(bundle, platform === "win32" ? "hide.exe" : "hide"));
const bundledResources = platform === "darwin" ? path.join(bundle, "Contents", "Resources") : path.join(bundle, "resources");
for (const name of [...shipped.map(([shippedName]) => shippedName), ...readerFiles]) {
  const file = path.join(bundledResources, name);
  fs.accessSync(file, fs.constants.X_OK);
  if (!fs.statSync(file).isFile()) throw new Error(`${name} did not land as a file in ${bundledResources}`);
}
if (platform === "win32") {
  // The files contracts/conpty.json pins and the file list the fetch writes beside them.
  const pinned = Object.keys(JSON.parse(fs.readFileSync(path.join(repo, "contracts", "conpty.json"), "utf8")).files);
  for (const file of [...pinned, "conpty-files.json"]) {
    if (!fs.statSync(path.join(bundledResources, HOLDER_CONPTY, file), { throwIfNoEntry: false })?.isFile()) {
      throw new Error(`the holder's ConPTY runtime ${file} did not land in ${path.join(bundledResources, HOLDER_CONPTY)}`);
    }
  }
}
if (platform === "darwin") {
  // Read back from the built app, like the fuses: a bundle without it ships a Mac that never connects directly.
  const reason = spawnSync("/usr/bin/plutil", ["-extract", "NSLocalNetworkUsageDescription", "raw", path.join(bundle, "Contents", "Info.plist")], { encoding: "utf8" });
  if (reason.status !== 0 || reason.stdout.trim() !== LOCAL_NETWORK_REASON) throw new Error("hide.app's Info.plist does not carry NSLocalNetworkUsageDescription");
  // A core and a pane holder that run outside the app get their identity
  // file from the contract, so the app has to say what the contract says.
  const drift = identityDrift(JSON.parse(run("/usr/bin/plutil", ["-convert", "json", "-o", "-", path.join(bundle, "Contents", "Info.plist")])));
  if (drift.length > 0) throw new Error(`hide.app's Info.plist differs from contracts/app-identity.json:\n${drift.join("\n")}`);
  for (const built of macosHelpers) {
    const helper = path.join(bundle, "Contents", "MacOS", path.basename(built));
    if (!fs.statSync(helper, { throwIfNoEntry: false })?.isFile()) throw new Error(`the macOS helper did not land at ${helper}`);
  }
  // A Developer ID bundle was signed inside the packager; a release's is notarized below.
  if (signing.mode === "adhoc") run("/usr/bin/codesign", ["--force", "--deep", "--sign", "-", "--timestamp=none", bundle], { stdio: "inherit" });
  run("/usr/bin/codesign", ["--verify", "--deep", "--strict", "--verbose=2", bundle], { stdio: "inherit" });
  // Signing the bundle again must not have given any helper another identity.
  for (const built of macosHelpers) {
    const name = path.basename(built);
    const helper = path.join(bundle, "Contents", "MacOS", name);
    const signed = spawnSync("/usr/bin/codesign", ["-dv", helper], { encoding: "utf8" }).stderr;
    if (!signed.includes(`Identifier=${APP_BUNDLE_ID}\n`)) throw new Error(`${name} is not signed as ${APP_BUNDLE_ID}: ${signed.trim()}`);
    if (signing.mode !== "adhoc" && !/flags=0x[0-9a-f]+\([^)]*runtime/.test(signed)) throw new Error(`${name} is not signed under the hardened runtime: ${signed.trim()}`);
  }
  // The programs that answer consent as the app outside it meet the
  // requirement the app's consent is kept under; one that does not would be
  // asked about under the path of each build, as before 1.3.0. A release
  // fails on it. A local identity may be another certificate (Apple
  // Development), which the requirement refuses by design: that build is
  // made, its programs keep their own names, and one line says so.
  if (signing.mode !== "adhoc") {
    for (const name of SIGNED_AS_APP) {
      const met = spawnSync("/usr/bin/codesign", ["--verify", "-R", `=${APP_IDENTITY.requirement}`, path.join(bundledResources, name)], { encoding: "utf8" });
      if (met.status === 0) continue;
      const refusal = `${name} does not meet the app's code requirement (contracts/app-identity.json): ${met.stderr.trim()}`;
      if (signing.mode === "developer-id") throw new Error(refusal);
      console.log(`package: ${refusal}; outside the app it answers macOS consent under its own name`);
    }
  }
  // Apple notarizes the checked bundle before any installer wraps it.
  if (signing.mode === "developer-id") notarizeApp(bundle, signing, out);
}

// An app carries neither a device kit's manifest nor another platform's
// programs; a device's kit is a release asset only.
if (fs.existsSync(path.join(bundledResources, DEVICE_BUNDLE_MANIFEST))) throw new Error("the device kit manifest must not ship in the app");
for (const devicePlatform of Object.keys(DEVICE_KITS)) {
  for (const name of releaseBinaries) {
    if (fs.existsSync(path.join(bundledResources, `${name}-${devicePlatform}`))) throw new Error("foreign device binaries must not ship in the app");
  }
}
// The installers wrap the app as it stands; a Developer ID build's dmg is
// signed and notarized there too.
const installers = await buildInstallers({ app: bundle, version, out: release, signing });
// What a downloader of the update gets is the zip, so Gatekeeper judges the app expanded from it.
if (signing?.mode === "developer-id") {
  const zip = Object.values(installers).find((file) => file.endsWith(".zip"));
  try {
    assertNotarized(zip, out);
  } catch (error) {
    fs.rmSync(release, { recursive: true, force: true });
    throw error;
  }
}

console.log(`bundle=${bundle}`);
console.log(`hide_version=${version}`);
console.log(`release=${release}`);
for (const file of Object.values(installers)) console.log(`installer=${file}`);
