import test from "node:test";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { execFileSync, spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const repoRoot = fileURLToPath(new URL("../..", import.meta.url));
const publicDir = fileURLToPath(new URL("../public", import.meta.url));
const cliShPath = path.join(publicDir, "cli");
const cliPs1Path = path.join(publicDir, "cli.ps1");
const vercelJsonPath = path.join(publicDir, "vercel.json");
const deviceKitsPath = path.join(repoRoot, "contracts/device-kits.json");

const cliSh = fs.readFileSync(cliShPath, "utf8");
const cliPs1 = fs.readFileSync(cliPs1Path, "utf8");
const deviceKits = JSON.parse(fs.readFileSync(deviceKitsPath, "utf8"));

function hostPlatform() {
  if (process.platform === "win32") {
    return process.arch === "x64" ? "windows-x86_64" : null;
  }
  const osName = process.platform === "darwin" ? "macos" : process.platform === "linux" ? "linux" : null;
  const archName = process.arch === "arm64" ? "aarch64" : process.arch === "x64" ? "x86_64" : null;
  return osName && archName ? `${osName}-${archName}` : null;
}

function sha256(buf) {
  return createHash("sha256").update(buf).digest("hex");
}

function tarBinary() {
  if (process.platform === "win32") {
    const sysTar = path.join(process.env.SystemRoot || "C:\\Windows", "System32", "tar.exe");
    if (fs.existsSync(sysTar)) return sysTar;
    return "tar.exe";
  }
  return "tar";
}

function makeFixtureBundle(rootDir, {
  platform,
  version = "1.9.0",
  format = deviceKits.format,
  hideContent = null,
  overrideArchiveSha = null,
  omitPlatform = false,
  minify = false,
} = {}) {
  const isWin = platform.startsWith("windows-");
  const binName = isWin ? "hide.exe" : "hide";
  const suffix = isWin ? ".exe" : "";
  const srcDir = path.join(rootDir, "src");
  const bundleDir = path.join(rootDir, "bundles");
  fs.mkdirSync(srcDir, { recursive: true });
  fs.mkdirSync(bundleDir, { recursive: true });

  const hideBytes = Buffer.from(
    hideContent ?? (isWin
      ? "fake-hide-windows-binary-1.9.0"
      : "#!/bin/sh\necho fake-hide-ran >> \"${FAKE_HIDE_SENTINEL:-/dev/null}\"\necho \"hide 1.9.0\"\n"),
    "utf8",
  );
  const otherBytes = Buffer.from("other-bundle-binary", "utf8");
  const files = {
    [binName]: hideBytes,
    [`hided${suffix}`]: otherBytes,
    [`hide-agent-hooks${suffix}`]: otherBytes,
    [`hide-holder${suffix}`]: otherBytes,
  };
  for (const [name, bytes] of Object.entries(files)) {
    const filePath = path.join(srcDir, name);
    fs.writeFileSync(filePath, bytes, { mode: 0o755 });
  }

  const asset = deviceKits.asset.replace("{platform}", platform).replace("{version}", version);
  const archivePath = path.join(bundleDir, asset);
  const names = Object.keys(files).sort();
  if (isWin) {
    execFileSync(tarBinary(), ["-czf", archivePath, "-C", srcDir, ...names]);
  } else {
    execFileSync(tarBinary(), ["--format", "ustar", "-czf", archivePath, "-C", srcDir, ...names], {
      env: { ...process.env, COPYFILE_DISABLE: "1" },
    });
  }

  const archiveBytes = fs.readFileSync(archivePath);
  const fileEntries = Object.fromEntries(
    Object.entries(files).map(([name, bytes]) => [
      name,
      { sha256: sha256(bytes), size: bytes.length },
    ]),
  );

  const platforms = {};
  if (!omitPlatform) {
    platforms[platform] = {
      asset,
      sha256: overrideArchiveSha ?? sha256(archiveBytes),
      size: archiveBytes.length,
      files: fileEntries,
    };
  }

  const manifest = {
    format,
    version,
    commit: "0123456789abcdef0123456789abcdef01234567",
    order: "100",
    platforms,
  };
  fs.writeFileSync(
    path.join(bundleDir, deviceKits.manifest),
    minify ? JSON.stringify(manifest) : `${JSON.stringify(manifest, null, 2)}\n`,
  );

  return { bundleDir, asset, archivePath, hideBytes };
}

function runCliSh(envOverrides, { pipeStdin = false } = {}) {
  const args = pipeStdin ? [] : [cliShPath];
  const env = {
    PATH: process.env.PATH ?? "/usr/bin:/bin",
    SHELL: "/bin/zsh",
    ...envOverrides,
  };
  return spawnSync("/bin/sh", args, {
    input: pipeStdin ? cliSh : undefined,
    env,
    encoding: "utf8",
  });
}

function runCliPs1(envOverrides) {
  const env = { ...process.env };
  for (const key of Object.keys(env)) {
    if (key.toUpperCase().startsWith("HIDE_")) delete env[key];
  }
  Object.assign(env, envOverrides);
  return spawnSync(
    "powershell.exe",
    ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", cliPs1Path],
    { env, encoding: "utf8" },
  );
}

test("vercel.json serves /cli and /cli.ps1 as UTF-8 plain text with nosniff", () => {
  const config = JSON.parse(fs.readFileSync(vercelJsonPath, "utf8"));
  for (const source of ["/cli", "/cli.ps1"]) {
    const rule = config.headers.find((entry) => entry.source === source);
    assert.ok(rule, `vercel.json defines headers for ${source}`);
    const map = Object.fromEntries(rule.headers.map((h) => [h.key.toLowerCase(), h.value]));
    assert.equal(map["content-type"], "text/plain; charset=utf-8");
    assert.equal(map["x-content-type-options"], "nosniff");
  }
});

test("both install scripts match contracts/device-kits.json format, manifest and asset pattern", () => {
  assert.ok(
    cliSh.includes(`MANIFEST_NAME="${deviceKits.manifest}"`),
    "cli manifest name matches contracts/device-kits.json",
  );
  assert.ok(
    cliSh.includes(`MANIFEST_FORMAT="${deviceKits.format}"`),
    "cli manifest format matches contracts/device-kits.json",
  );
  const shAsset = deviceKits.asset.replace("{platform}", "${platform}").replace("{version}", "${manifest_version}");
  assert.ok(cliSh.includes(`asset_name="${shAsset}"`), "cli asset pattern matches contracts/device-kits.json");

  assert.ok(
    cliPs1.includes(`$ManifestName = '${deviceKits.manifest}'`),
    "cli.ps1 manifest name matches contracts/device-kits.json",
  );
  assert.ok(
    cliPs1.includes(`$ManifestFormat = ${deviceKits.format}`),
    "cli.ps1 manifest format matches contracts/device-kits.json",
  );
  const psAsset = deviceKits.asset.replace("{platform}", "$platform").replace("{version}", "$manifestVersion");
  assert.ok(cliPs1.includes(`$assetName = "${psAsset}"`), "cli.ps1 asset pattern matches contracts/device-kits.json");
});

const platform = hostPlatform();
const posixTest = process.platform !== "win32" && platform ? test : test.skip;
const winTest = process.platform === "win32" && platform ? test : test.skip;

posixTest("site/public/cli passes sh -n (and shellcheck when installed)", () => {
  const syntax = spawnSync("/bin/sh", ["-n", cliShPath], { encoding: "utf8" });
  assert.equal(syntax.status, 0, syntax.stderr);

  const which = spawnSync("/bin/sh", ["-c", "command -v shellcheck"], { encoding: "utf8" });
  if (which.status === 0) {
    const sc = spawnSync("shellcheck", ["-s", "sh", cliShPath], { encoding: "utf8" });
    assert.equal(sc.status, 0, `${sc.stdout}\n${sc.stderr}`);
  }
});

posixTest("site/public/cli installs only hide from a local bundle via stdin pipe, never runs it, advises on PATH and updates a plain file", () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "hide-cli-test-"));
  try {
    const home = path.join(root, "home");
    const tmp = path.join(root, "tmp");
    const sentinel = path.join(root, "ran");
    fs.mkdirSync(home, { recursive: true });
    fs.mkdirSync(tmp, { recursive: true });
    const { bundleDir, hideBytes } = makeFixtureBundle(root, { platform, version: "1.9.0-main.abc1234" });

    const res = runCliSh({
      HOME: home,
      TMPDIR: tmp,
      FAKE_HIDE_SENTINEL: sentinel,
      HIDE_GET_BUNDLE_DIR: bundleDir,
    }, { pipeStdin: true });

    assert.equal(res.status, 0, `stderr: ${res.stderr}\nstdout: ${res.stdout}`);
    const binDir = path.join(home, ".local", "bin");
    assert.deepEqual(fs.readdirSync(binDir), ["hide"]);
    const installed = path.join(binDir, "hide");
    assert.deepEqual(fs.readFileSync(installed), hideBytes);
    assert.equal(fs.statSync(installed).mode & 0o111, 0o111, "hide is executable");
    assert.equal(fs.existsSync(sentinel), false, "installer never executes hide");
    assert.deepEqual(fs.readdirSync(tmp), [], "temp directory is cleaned up");
    assert.match(res.stdout, /Installed hide 1\.9\.0-main\.abc1234/);
    assert.match(res.stdout, /is not on your PATH/);
    assert.match(res.stdout, /export PATH="/);
    assert.match(res.stdout, new RegExp(`Or run it directly:\\s+${installed.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}`));

    // Re-running with a newer bundle replaces the plain file (update path) and omits PATH warning when on PATH.
    const nextRoot = path.join(root, "next");
    const { bundleDir: nextBundle, hideBytes: nextBytes } = makeFixtureBundle(nextRoot, {
      platform,
      version: "2.0.0",
      hideContent: "#!/bin/sh\necho \"hide 2.0.0\"\n",
    });
    const onPath = runCliSh({
      HOME: home,
      TMPDIR: tmp,
      PATH: `${binDir}:${process.env.PATH ?? "/usr/bin:/bin"}`,
      HIDE_GET_BUNDLE_DIR: nextBundle,
    });
    assert.equal(onPath.status, 0, onPath.stderr);
    assert.doesNotMatch(onPath.stdout, /is not on your PATH/);
    assert.deepEqual(fs.readFileSync(installed), nextBytes);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

posixTest("site/public/cli parses minified manifests and honors HIDE_GET_DIR", () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "hide-cli-min-"));
  try {
    const home = path.join(root, "home");
    const customDir = path.join(root, "custom-bin");
    fs.mkdirSync(home, { recursive: true });
    const { bundleDir, hideBytes } = makeFixtureBundle(root, { platform, version: "2.0.1", minify: true });

    const res = runCliSh({
      HOME: home,
      HIDE_GET_DIR: customDir,
      HIDE_GET_BUNDLE_DIR: bundleDir,
    });
    assert.equal(res.status, 0, res.stderr);
    assert.deepEqual(fs.readdirSync(customDir), ["hide"]);
    assert.deepEqual(fs.readFileSync(path.join(customDir, "hide")), hideBytes);
    assert.equal(fs.existsSync(path.join(home, ".local", "bin")), false);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

posixTest("site/public/cli preserves an existing symlink (live -> exit 0, dangling -> exit 1) without downloading", () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "hide-cli-link-"));
  try {
    // Live symlink (e.g. installed by Hide's app kit)
    const homeLive = path.join(root, "home-live");
    const binLive = path.join(homeLive, ".local", "bin");
    const appTarget = path.join(root, "hide.app/Contents/Resources/hide");
    fs.mkdirSync(binLive, { recursive: true });
    fs.mkdirSync(path.dirname(appTarget), { recursive: true });
    fs.writeFileSync(appTarget, "app-owned-hide", { mode: 0o755 });
    const linkLive = path.join(binLive, "hide");
    fs.symlinkSync(appTarget, linkLive);

    // Put a failing curl shim on PATH to prove no download is attempted.
    const shimDir = path.join(root, "shim");
    fs.mkdirSync(shimDir, { recursive: true });
    const curlCalled = path.join(root, "curl-called");
    fs.writeFileSync(path.join(shimDir, "curl"), `#!/bin/sh\ntouch "${curlCalled}"\nexit 99\n`, { mode: 0o755 });

    const liveRes = runCliSh({
      HOME: homeLive,
      PATH: `${shimDir}:${process.env.PATH ?? "/usr/bin:/bin"}`,
    });
    assert.equal(liveRes.status, 0, `stderr: ${liveRes.stderr}\nstdout: ${liveRes.stdout}`);
    assert.equal(fs.lstatSync(linkLive).isSymbolicLink(), true, "symlink stays a symlink");
    assert.equal(fs.readlinkSync(linkLive), appTarget, "symlink target unchanged");
    assert.equal(fs.readFileSync(appTarget, "utf8"), "app-owned-hide", "target file untouched");
    assert.equal(fs.existsSync(curlCalled), false, "no download attempted");
    assert.match(liveRes.stdout, /already installed/);
    assert.ok(liveRes.stdout.includes(linkLive), "prints full path");
    assert.ok(liveRes.stdout.includes(appTarget), "prints symlink target");

    // Dangling symlink (e.g. left after uninstalling Hide)
    const homeDead = path.join(root, "home-dead");
    const binDead = path.join(homeDead, ".local", "bin");
    const missingTarget = path.join(root, "gone/hide.app/Contents/Resources/hide");
    fs.mkdirSync(binDead, { recursive: true });
    const linkDead = path.join(binDead, "hide");
    fs.symlinkSync(missingTarget, linkDead);

    const deadRes = runCliSh({
      HOME: homeDead,
      PATH: `${shimDir}:${process.env.PATH ?? "/usr/bin:/bin"}`,
    });
    assert.notEqual(deadRes.status, 0, "dangling symlink must fail");
    assert.equal(fs.lstatSync(linkDead).isSymbolicLink(), true, "dangling symlink left untouched");
    assert.equal(fs.readlinkSync(linkDead), missingTarget);
    assert.equal(fs.existsSync(curlCalled), false, "no download attempted for dangling link");
    assert.match(deadRes.stderr, /missing file/);
    assert.ok(deadRes.stderr.includes(linkDead));
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

posixTest("site/public/cli refuses a directory at the destination", () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "hide-cli-dir-"));
  try {
    const home = path.join(root, "home");
    const destDir = path.join(home, ".local", "bin", "hide");
    fs.mkdirSync(destDir, { recursive: true });
    const res = runCliSh({ HOME: home });
    assert.notEqual(res.status, 0);
    assert.match(res.stderr, /is a directory/);
    assert.equal(fs.statSync(destDir).isDirectory(), true);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

posixTest("site/public/cli refuses a bad archive digest and leaves existing files untouched", () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "hide-cli-bad-"));
  try {
    const home = path.join(root, "home");
    const tmp = path.join(root, "tmp");
    const binDir = path.join(home, ".local", "bin");
    fs.mkdirSync(binDir, { recursive: true });
    fs.mkdirSync(tmp, { recursive: true });
    const existing = path.join(binDir, "hide");
    fs.writeFileSync(existing, "previous-binary");

    const { bundleDir } = makeFixtureBundle(root, { platform, overrideArchiveSha: "0".repeat(64) });
    const res = runCliSh({ HOME: home, TMPDIR: tmp, HIDE_GET_BUNDLE_DIR: bundleDir });

    assert.notEqual(res.status, 0);
    assert.match(res.stderr, /checksum mismatch/);
    assert.equal(fs.readFileSync(existing, "utf8"), "previous-binary", "existing binary stays intact");
    assert.deepEqual(fs.readdirSync(binDir), ["hide"], "no staged partial file left behind");
    assert.deepEqual(fs.readdirSync(tmp), [], "temp directory is cleaned up");
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

posixTest("site/public/cli refuses unsupported formats and missing platforms", () => {
  for (const [label, opts, pattern] of [
    ["old format", { format: 3 }, /unsupported device-bundles\.json format/],
    ["missing platform", { omitPlatform: true }, /no hide bundle for/],
  ]) {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "hide-cli-refuse-"));
    try {
      const home = path.join(root, "home");
      fs.mkdirSync(home, { recursive: true });
      const { bundleDir } = makeFixtureBundle(root, { platform, ...opts });
      const res = runCliSh({ HOME: home, HIDE_GET_BUNDLE_DIR: bundleDir });
      assert.notEqual(res.status, 0, `${label} must fail`);
      assert.match(res.stderr, pattern);
      assert.equal(fs.existsSync(path.join(home, ".local", "bin")), false);
    } finally {
      fs.rmSync(root, { recursive: true, force: true });
    }
  }
});

posixTest("site/public/cli downloads over HTTPS via curl with stall/max bounds for latest and explicit version, and fails on 404 or prerelease", () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "hide-cli-curl-"));
  try {
    const { bundleDir, asset, hideBytes } = makeFixtureBundle(root, { platform, version: "1.4.3" });
    const manifestPath = path.join(bundleDir, "device-bundles.json");
    const archivePath = path.join(bundleDir, asset);
    const prereleaseManifestPath = path.join(root, "pre-manifest.json");
    const parsed = JSON.parse(fs.readFileSync(manifestPath, "utf8"));
    fs.writeFileSync(prereleaseManifestPath, JSON.stringify({ ...parsed, version: "1.5.0-rc.1" }));

    const shimDir = path.join(root, "shim");
    fs.mkdirSync(shimDir, { recursive: true });
    const logPath = path.join(root, "curl-log.txt");
    fs.writeFileSync(
      path.join(shimDir, "curl"),
      `#!/bin/sh
set -eu
printf '%s\\n' "$*" >> "${logPath}"
out=""
url=""
while [ "$#" -gt 0 ]; do
  case "$1" in
    -o) out="$2"; shift 2 ;;
    https://*|http://*) url="$1"; shift ;;
    *) shift ;;
  esac
done
case "\${FAKE_CURL_MODE:-ok}" in
  404-archive)
    case "$url" in *.tar.gz) exit 22 ;; esac
    ;;
  prerelease)
    case "$url" in */releases/latest/download/device-bundles.json) cp "${prereleaseManifestPath}" "$out"; exit 0 ;; esac
    ;;
esac
case "$url" in
  https://github.com/with-hide/hide/releases/latest/download/device-bundles.json|https://github.com/with-hide/hide/releases/download/v1.4.3/device-bundles.json)
    cp "${manifestPath}" "$out"
    ;;
  https://github.com/with-hide/hide/releases/download/v1.4.3/${asset})
    cp "${archivePath}" "$out"
    ;;
  *)
    exit 22
    ;;
esac
`,
      { mode: 0o755 },
    );

    const shimPath = `${shimDir}:${process.env.PATH ?? "/usr/bin:/bin"}`;

    // Latest stable release fetches latest manifest then pins download to v1.4.3 with HTTPS-only and 30s/1800s bounds.
    const home1 = path.join(root, "home-latest");
    fs.mkdirSync(home1, { recursive: true });
    const latest = runCliSh({ HOME: home1, PATH: shimPath });
    assert.equal(latest.status, 0, latest.stderr);
    assert.deepEqual(fs.readFileSync(path.join(home1, ".local", "bin", "hide")), hideBytes);
    const lines = fs.readFileSync(logPath, "utf8").trim().split("\n");
    assert.equal(lines.length, 2);
    for (const line of lines) {
      assert.match(line, /--proto =https/);
      assert.match(line, /--tlsv1\.2/);
      assert.match(line, /--speed-limit 1 --speed-time 30 --max-time 1800/);
    }
    assert.match(lines[0], /https:\/\/github\.com\/with-hide\/hide\/releases\/latest\/download\/device-bundles\.json$/);
    assert.match(lines[1], new RegExp(`https://github\\.com/with-hide/hide/releases/download/v1\\.4\\.3/${asset.replace(/\./g, "\\.")}$`));

    // Explicit version override fetches versioned manifest directly.
    fs.writeFileSync(logPath, "");
    const home2 = path.join(root, "home-ver");
    fs.mkdirSync(home2, { recursive: true });
    const explicit = runCliSh({ HOME: home2, PATH: shimPath, HIDE_GET_VERSION: "v1.4.3" });
    assert.equal(explicit.status, 0, explicit.stderr);
    const vLines = fs.readFileSync(logPath, "utf8").trim().split("\n");
    assert.equal(vLines.length, 2);
    assert.match(vLines[0], /https:\/\/github\.com\/with-hide\/hide\/releases\/download\/v1\.4\.3\/device-bundles\.json$/);

    // Archive 404 leaves nothing installed.
    const home3 = path.join(root, "home-404");
    fs.mkdirSync(home3, { recursive: true });
    const missing = runCliSh({ HOME: home3, PATH: shimPath, FAKE_CURL_MODE: "404-archive" });
    assert.notEqual(missing.status, 0);
    assert.match(missing.stderr, /download failed/);
    assert.equal(fs.existsSync(path.join(home3, ".local", "bin")), false);

    // Prerelease returned from /releases/latest is refused.
    const home4 = path.join(root, "home-pre");
    fs.mkdirSync(home4, { recursive: true });
    const pre = runCliSh({ HOME: home4, PATH: shimPath, FAKE_CURL_MODE: "prerelease" });
    assert.notEqual(pre.status, 0);
    assert.match(pre.stderr, /not a stable version/);
    assert.equal(fs.existsSync(path.join(home4, ".local", "bin")), false);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

posixTest("site/public/cli exits non-zero and cleans up TMPDIR on SIGTERM", async () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "hide-cli-sig-"));
  try {
    const home = path.join(root, "home");
    const tmp = path.join(root, "tmp");
    const shimDir = path.join(root, "shim");
    fs.mkdirSync(home, { recursive: true });
    fs.mkdirSync(tmp, { recursive: true });
    fs.mkdirSync(shimDir, { recursive: true });
    fs.writeFileSync(
      path.join(shimDir, "curl"),
      "#!/bin/sh\necho CURL_STARTED >&2\nexec sleep 30\n",
      { mode: 0o755 },
    );

    const result = await new Promise((resolve, reject) => {
      const child = spawn("/bin/sh", [cliShPath], {
        detached: true,
        env: {
          HOME: home,
          TMPDIR: tmp,
          PATH: `${shimDir}:${process.env.PATH ?? "/usr/bin:/bin"}`,
        },
      });
      let stderr = "";
      let signalled = false;
      child.stderr.on("data", (chunk) => {
        stderr += chunk.toString("utf8");
        if (!signalled && stderr.includes("CURL_STARTED")) {
          signalled = true;
          process.kill(-child.pid, "SIGTERM");
        }
      });
      child.on("error", reject);
      child.on("close", (code, signal) => resolve({ code, signal, stderr }));
    });

    assert.ok(result.code !== 0 || result.signal === "SIGTERM", `expected non-zero exit, got code=${result.code} signal=${result.signal}`);
    assert.deepEqual(fs.readdirSync(tmp), [], "work directory cleaned up after SIGTERM");
    assert.equal(fs.existsSync(path.join(home, ".local", "bin")), false, "nothing installed");
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

posixTest("site/public/cli refuses Intel Macs, unsupported architectures and musl Linux cleanly", () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "hide-cli-arch-"));
  try {
    for (const [label, osOut, archOut, lddOut, pattern] of [
      ["Intel Mac", "Darwin", "x86_64", null, /Intel Macs are not supported/],
      ["Linux mips64", "Linux", "mips64", "ldd (GNU libc) 2.39", /unsupported architecture/],
      ["Alpine musl", "Linux", "x86_64", "musl libc (x86_64)\nVersion 1.2.5", /require glibc/],
    ]) {
      const slug = label.replace(/\s+/g, "-");
      const shimDir = path.join(root, slug);
      const home = path.join(root, `home-${slug}`);
      fs.mkdirSync(shimDir, { recursive: true });
      fs.mkdirSync(home, { recursive: true });
      fs.writeFileSync(
        path.join(shimDir, "uname"),
        `#!/bin/sh\ncase "$1" in -s) echo "${osOut}" ;; -m) echo "${archOut}" ;; esac\n`,
        { mode: 0o755 },
      );
      fs.writeFileSync(path.join(shimDir, "sysctl"), "#!/bin/sh\necho 0\n", { mode: 0o755 });
      if (lddOut !== null) {
        fs.writeFileSync(
          path.join(shimDir, "ldd"),
          `#!/bin/sh\nprintf '%s\\n' '${lddOut}' >&2\nexit 1\n`,
          { mode: 0o755 },
        );
      }

      const res = runCliSh({
        HOME: home,
        PATH: `${shimDir}:${process.env.PATH ?? "/usr/bin:/bin"}`,
      });
      assert.notEqual(res.status, 0, `${label} must fail`);
      assert.match(res.stderr, pattern);
    }
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

winTest("site/public/cli.ps1 installs only hide.exe, updates a plain file, preserves the kit's command and refuses bad digests or ARM64", () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "hide-cli-win-"));
  try {
    const profile = path.join(root, "profile");
    const localAppData = path.join(root, "localappdata");
    const tempDir = path.join(root, "temp");
    fs.mkdirSync(profile, { recursive: true });
    fs.mkdirSync(localAppData, { recursive: true });
    fs.mkdirSync(tempDir, { recursive: true });

    const { bundleDir, hideBytes } = makeFixtureBundle(root, { platform, version: "1.9.0-main.abc1234" });

    // 1. Fresh install into %LOCALAPPDATA%\hide\bin
    const res = runCliPs1({
      USERPROFILE: profile,
      LOCALAPPDATA: localAppData,
      TEMP: tempDir,
      TMP: tempDir,
      HIDE_GET_BUNDLE_DIR: bundleDir,
    });
    assert.equal(res.status, 0, `stderr: ${res.stderr}\nstdout: ${res.stdout}`);
    const binDir = path.join(localAppData, "hide", "bin");
    const installed = path.join(binDir, "hide.exe");
    assert.deepEqual(fs.readdirSync(binDir), ["hide.exe"]);
    assert.deepEqual(fs.readFileSync(installed), hideBytes);
    assert.deepEqual(fs.readdirSync(tempDir), [], "temp directory is cleaned up");
    assert.match(res.stdout, /Installed hide 1\.9\.0-main\.abc1234/);
    assert.match(res.stdout, /Or run it directly:/);
    assert.ok(res.stdout.includes(installed), "prints full path to hide.exe");
    assert.doesNotMatch(res.stdout, /SetEnvironmentVariable/, "does not suggest expanding user Path");

    // 2. Bad digest leaves existing hide.exe untouched and temp dir clean.
    const badRoot = path.join(root, "bad");
    const { bundleDir: badBundle } = makeFixtureBundle(badRoot, {
      platform,
      version: "2.0.0",
      overrideArchiveSha: "0".repeat(64),
    });
    const badRes = runCliPs1({
      USERPROFILE: profile,
      LOCALAPPDATA: localAppData,
      TEMP: tempDir,
      TMP: tempDir,
      HIDE_GET_BUNDLE_DIR: badBundle,
    });
    assert.notEqual(badRes.status, 0, "bad digest must fail");
    assert.match(`${badRes.stderr}\n${badRes.stdout}`, /checksum mismatch/);
    assert.deepEqual(fs.readFileSync(installed), hideBytes, "existing hide.exe stays intact");
    assert.deepEqual(fs.readdirSync(binDir), ["hide.exe"], "no staged partial file left behind");
    assert.deepEqual(fs.readdirSync(tempDir), [], "temp directory cleaned after failure");

    // 3. Re-run with valid newer bundle replaces plain hide.exe (update path).
    const nextRoot = path.join(root, "next");
    const { bundleDir: nextBundle, hideBytes: nextBytes } = makeFixtureBundle(nextRoot, {
      platform,
      version: "2.0.0",
      hideContent: "fake-hide-windows-binary-2.0.0",
    });
    const updRes = runCliPs1({
      USERPROFILE: profile,
      LOCALAPPDATA: localAppData,
      TEMP: tempDir,
      TMP: tempDir,
      HIDE_GET_BUNDLE_DIR: nextBundle,
    });
    assert.equal(updRes.status, 0, updRes.stderr);
    assert.deepEqual(fs.readFileSync(installed), nextBytes);

    // 4. Hide's own command in %USERPROFILE%\.local\bin, hide.exe with its
    // hide.shim or an earlier Hide's hide.cmd, is preserved and nothing is installed.
    const kitForms = [
      { name: "app", files: { "hide.exe": "kit link to hide.exe", "hide.shim": '# Hide kit command. Managed by Hide.\r\npath = "C:\\x\\hide.exe"\r\n' } },
      { name: "earlier", files: { "hide.cmd": "@echo off\r\nrem Hide kit command\r\n" } },
    ];
    for (const form of kitForms) {
      const appProfile = path.join(root, `${form.name}-profile`);
      const appLocal = path.join(root, `${form.name}-local`);
      const kitDir = path.join(appProfile, ".local", "bin");
      fs.mkdirSync(kitDir, { recursive: true });
      fs.mkdirSync(appLocal, { recursive: true });
      for (const [name, text] of Object.entries(form.files)) fs.writeFileSync(path.join(kitDir, name), text);

      const kitRes = runCliPs1({
        USERPROFILE: appProfile,
        LOCALAPPDATA: appLocal,
        TEMP: tempDir,
        TMP: tempDir,
        HIDE_GET_BUNDLE_DIR: bundleDir,
      });
      assert.equal(kitRes.status, 0, kitRes.stderr);
      for (const [name, text] of Object.entries(form.files)) {
        assert.equal(fs.readFileSync(path.join(kitDir, name), "utf8"), text, `${form.name}: ${name}`);
      }
      assert.equal(fs.existsSync(path.join(appLocal, "hide")), false, `${form.name}: nothing installed beside the kit's command`);
      assert.match(kitRes.stdout, /already installed/);
      assert.ok(kitRes.stdout.includes(path.join(kitDir, Object.keys(form.files)[0])), kitRes.stdout);
      assert.match(kitRes.stdout, /If Hide was removed/);
    }

    // 5. Unsupported Windows ARM64 architecture is refused cleanly.
    const armRes = runCliPs1({
      USERPROFILE: profile,
      LOCALAPPDATA: localAppData,
      PROCESSOR_ARCHITEW6432: "ARM64",
    });
    assert.notEqual(armRes.status, 0);
    assert.match(`${armRes.stderr}\n${armRes.stdout}`, /Windows ARM/);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});
