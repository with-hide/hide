import test from "node:test";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { execFileSync, spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const publicDir = fileURLToPath(new URL("../public", import.meta.url));
const cliShPath = path.join(publicDir, "cli");
const cliPs1Path = path.join(publicDir, "cli.ps1");
const vercelJsonPath = path.join(publicDir, "vercel.json");

const cliSh = fs.readFileSync(cliShPath, "utf8");
const cliPs1 = fs.readFileSync(cliPs1Path, "utf8");

function hostPlatform() {
  const osName = process.platform === "darwin" ? "macos" : process.platform === "linux" ? "linux" : null;
  const archName = process.arch === "arm64" ? "aarch64" : process.arch === "x64" ? "x86_64" : null;
  return osName && archName ? `${osName}-${archName}` : null;
}

function sha256(buf) {
  return createHash("sha256").update(buf).digest("hex");
}

function makeFixtureBundle(rootDir, {
  platform,
  version = "1.9.0",
  format = 4,
  hideContent = "#!/bin/sh\necho fake-hide-ran >> \"${FAKE_HIDE_SENTINEL:-/dev/null}\"\necho \"hide 1.9.0\"\n",
  overrideAsset = null,
  overrideArchiveSha = null,
  overrideBinSha = null,
  omitPlatform = false,
  minify = false,
} = {}) {
  const srcDir = path.join(rootDir, "src");
  const bundleDir = path.join(rootDir, "bundles");
  fs.mkdirSync(srcDir, { recursive: true });
  fs.mkdirSync(bundleDir, { recursive: true });

  const hideBytes = Buffer.from(hideContent, "utf8");
  const otherBytes = Buffer.from("#!/bin/sh\necho should-not-run >&2\nexit 99\n", "utf8");
  const files = {
    hide: hideBytes,
    hided: otherBytes,
    "hide-agent-hooks": otherBytes,
    "hide-holder": otherBytes,
  };
  for (const [name, bytes] of Object.entries(files)) {
    const filePath = path.join(srcDir, name);
    fs.writeFileSync(filePath, bytes, { mode: 0o755 });
  }

  const asset = `hide-device-${platform}-${version}.tar.gz`;
  const archivePath = path.join(bundleDir, asset);
  execFileSync("tar", ["--format", "ustar", "-czf", archivePath, "-C", srcDir, ...Object.keys(files).sort()], {
    env: { ...process.env, COPYFILE_DISABLE: "1" },
  });

  const archiveBytes = fs.readFileSync(archivePath);
  const fileEntries = Object.fromEntries(
    Object.entries(files).map(([name, bytes]) => [
      name,
      {
        sha256: name === "hide" && overrideBinSha !== null ? overrideBinSha : sha256(bytes),
        size: bytes.length,
      },
    ]),
  );

  const platforms = {};
  if (!omitPlatform) {
    // Deliberately put `files` before `asset`/`sha256` when minified to verify key-order independence.
    platforms[platform] = minify
      ? {
          files: fileEntries,
          sha256: overrideArchiveSha ?? sha256(archiveBytes),
          asset: overrideAsset ?? asset,
          size: archiveBytes.length,
        }
      : {
          asset: overrideAsset ?? asset,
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
    path.join(bundleDir, "device-bundles.json"),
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

function runCliShAsync(envOverrides, { pipeStdin = false } = {}) {
  const args = pipeStdin ? [] : [cliShPath];
  const env = {
    PATH: process.env.PATH ?? "/usr/bin:/bin",
    SHELL: "/bin/zsh",
    ...envOverrides,
  };
  return new Promise((resolve, reject) => {
    const child = spawn("/bin/sh", args, { env });
    let stdout = "";
    let stderr = "";
    child.stdout.on("data", (chunk) => { stdout += chunk.toString("utf8"); });
    child.stderr.on("data", (chunk) => { stderr += chunk.toString("utf8"); });
    child.on("error", reject);
    child.on("close", (status) => resolve({ status, stdout, stderr }));
    if (pipeStdin) {
      child.stdin.end(cliSh);
    } else {
      child.stdin.end();
    }
  });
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

test("both install scripts use HIDE_CLI_* overrides, avoid HIDE_INSTALL_*, and start no daemon or sudo", () => {
  for (const [name, body] of [["cli", cliSh], ["cli.ps1", cliPs1]]) {
    assert.doesNotMatch(body, /HIDE_INSTALL_/, `${name} avoids HIDE_INSTALL_* variables`);
    for (const key of ["HIDE_CLI_DIR", "HIDE_CLI_VERSION", "HIDE_CLI_BUNDLE_DIR", "HIDE_CLI_BASE_URL"]) {
      assert.ok(body.includes(key), `${name} supports ${key}`);
    }
    assert.doesNotMatch(body, /\bsudo\b/, `${name} never invokes sudo`);
    assert.doesNotMatch(body, /\bhide\s+connect\b|\bhided\b|\bhide-holder\b/, `${name} never starts a daemon or holder`);
  }
});

test("site/public/cli passes sh -n (and shellcheck when installed)", () => {
  const syntax = spawnSync("/bin/sh", ["-n", cliShPath], { encoding: "utf8" });
  assert.equal(syntax.status, 0, syntax.stderr);

  const which = spawnSync("/bin/sh", ["-c", "command -v shellcheck"], { encoding: "utf8" });
  if (which.status === 0) {
    const sc = spawnSync("shellcheck", ["-s", "sh", cliShPath], { encoding: "utf8" });
    assert.equal(sc.status, 0, `${sc.stdout}\n${sc.stderr}`);
  }
});

const platform = hostPlatform();
const posixTest = platform ? test : test.skip;

posixTest("site/public/cli installs only hide from a local bundle via stdin pipe, never runs it, and advises on PATH", () => {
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
      HIDE_CLI_BUNDLE_DIR: bundleDir,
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

    // Re-running with the install dir on PATH omits the PATH warning.
    const onPath = runCliSh({
      HOME: home,
      TMPDIR: tmp,
      PATH: `${binDir}:${process.env.PATH ?? "/usr/bin:/bin"}`,
      HIDE_CLI_BUNDLE_DIR: bundleDir,
    });
    assert.equal(onPath.status, 0, onPath.stderr);
    assert.doesNotMatch(onPath.stdout, /is not on your PATH/);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

posixTest("site/public/cli parses minified manifests with reordered keys and honors HIDE_CLI_DIR", () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "hide-cli-min-"));
  try {
    const home = path.join(root, "home");
    const customDir = path.join(root, "custom-bin");
    fs.mkdirSync(home, { recursive: true });
    const { bundleDir, hideBytes } = makeFixtureBundle(root, { platform, version: "2.0.1", minify: true });

    const res = runCliSh({
      HOME: home,
      HIDE_CLI_DIR: customDir,
      HIDE_CLI_BUNDLE_DIR: bundleDir,
    });
    assert.equal(res.status, 0, res.stderr);
    assert.deepEqual(fs.readdirSync(customDir), ["hide"]);
    assert.deepEqual(fs.readFileSync(path.join(customDir, "hide")), hideBytes);
    assert.equal(fs.existsSync(path.join(home, ".local", "bin")), false);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

posixTest("site/public/cli refuses bad archive or binary digests and leaves existing files untouched", () => {
  for (const kind of ["archive", "binary"]) {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), `hide-cli-bad-${kind}-`));
    try {
      const home = path.join(root, "home");
      const tmp = path.join(root, "tmp");
      const binDir = path.join(home, ".local", "bin");
      fs.mkdirSync(binDir, { recursive: true });
      fs.mkdirSync(tmp, { recursive: true });
      const existing = path.join(binDir, "hide");
      fs.writeFileSync(existing, "previous-binary");

      const badSha = "0".repeat(64);
      const { bundleDir } = makeFixtureBundle(root, {
        platform,
        overrideArchiveSha: kind === "archive" ? badSha : null,
        overrideBinSha: kind === "binary" ? badSha : null,
      });

      const res = runCliSh({
        HOME: home,
        TMPDIR: tmp,
        HIDE_CLI_BUNDLE_DIR: bundleDir,
      });
      assert.notEqual(res.status, 0, `${kind} mismatch must fail`);
      assert.match(res.stderr, /checksum mismatch/);
      assert.equal(fs.readFileSync(existing, "utf8"), "previous-binary", "existing binary stays intact");
      assert.deepEqual(fs.readdirSync(binDir), ["hide"], "no staged partial file left behind");
      assert.deepEqual(fs.readdirSync(tmp), [], "temp directory is cleaned up");
    } finally {
      fs.rmSync(root, { recursive: true, force: true });
    }
  }
});

posixTest("site/public/cli refuses unexpected asset names, unsupported formats and missing platforms", () => {
  for (const [label, opts, pattern] of [
    ["asset traversal", { overrideAsset: "../evil.tar.gz" }, /unexpected bundle filename/],
    ["old format", { format: 3 }, /unsupported device-bundles\.json format/],
    ["missing platform", { omitPlatform: true }, /no hide bundle for/],
  ]) {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "hide-cli-refuse-"));
    try {
      const home = path.join(root, "home");
      fs.mkdirSync(home, { recursive: true });
      const { bundleDir } = makeFixtureBundle(root, { platform, ...opts });
      const res = runCliSh({ HOME: home, HIDE_CLI_BUNDLE_DIR: bundleDir });
      assert.notEqual(res.status, 0, `${label} must fail`);
      assert.match(res.stderr, pattern);
      assert.equal(fs.existsSync(path.join(home, ".local", "bin")), false);
    } finally {
      fs.rmSync(root, { recursive: true, force: true });
    }
  }
});

posixTest("site/public/cli downloads over HTTP for latest and explicit version, and fails cleanly on 404 or prerelease", async () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "hide-cli-http-"));
  let server;
  try {
    const { bundleDir, asset, hideBytes } = makeFixtureBundle(root, { platform, version: "1.4.3" });
    const manifestBytes = fs.readFileSync(path.join(bundleDir, "device-bundles.json"));
    const archiveBytes = fs.readFileSync(path.join(bundleDir, asset));
    const prereleaseManifest = Buffer.from(
      JSON.stringify({ ...JSON.parse(manifestBytes.toString("utf8")), version: "1.5.0-rc.1" }),
      "utf8",
    );

    let mode = "ok";
    const seenUrls = [];
    server = http.createServer((req, res) => {
      seenUrls.push(req.url);
      if (mode === "404-archive" && req.url.endsWith(".tar.gz")) {
        res.writeHead(404);
        res.end("not found");
        return;
      }
      if (mode === "prerelease" && req.url === "/releases/latest/download/device-bundles.json") {
        res.writeHead(200, { "Content-Type": "application/json" });
        res.end(prereleaseManifest);
        return;
      }
      if (req.url === "/releases/latest/download/device-bundles.json" || req.url === "/releases/download/v1.4.3/device-bundles.json") {
        res.writeHead(200, { "Content-Type": "application/json" });
        res.end(manifestBytes);
        return;
      }
      if (req.url === `/releases/download/v1.4.3/${asset}`) {
        res.writeHead(200, { "Content-Type": "application/gzip" });
        res.end(archiveBytes);
        return;
      }
      res.writeHead(404);
      res.end("not found");
    });

    await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
    const { port } = server.address();
    const baseUrl = `http://127.0.0.1:${port}`;

    // Latest stable release fetches latest manifest then pins download to v1.4.3.
    const home1 = path.join(root, "home-latest");
    fs.mkdirSync(home1, { recursive: true });
    const latest = await runCliShAsync({ HOME: home1, HIDE_CLI_BASE_URL: baseUrl });
    assert.equal(latest.status, 0, latest.stderr);
    assert.deepEqual(fs.readFileSync(path.join(home1, ".local", "bin", "hide")), hideBytes);
    assert.deepEqual(seenUrls, [
      "/releases/latest/download/device-bundles.json",
      `/releases/download/v1.4.3/${asset}`,
    ]);

    // Explicit version override fetches versioned manifest directly.
    seenUrls.length = 0;
    const home2 = path.join(root, "home-ver");
    fs.mkdirSync(home2, { recursive: true });
    const explicit = await runCliShAsync({ HOME: home2, HIDE_CLI_BASE_URL: baseUrl, HIDE_CLI_VERSION: "v1.4.3" });
    assert.equal(explicit.status, 0, explicit.stderr);
    assert.deepEqual(seenUrls, [
      "/releases/download/v1.4.3/device-bundles.json",
      `/releases/download/v1.4.3/${asset}`,
    ]);

    // Archive HTTP error leaves nothing installed.
    mode = "404-archive";
    const home3 = path.join(root, "home-404");
    fs.mkdirSync(home3, { recursive: true });
    const missing = await runCliShAsync({ HOME: home3, HIDE_CLI_BASE_URL: baseUrl });
    assert.notEqual(missing.status, 0);
    assert.match(missing.stderr, /download failed/);
    assert.equal(fs.existsSync(path.join(home3, ".local", "bin")), false);

    // Prerelease returned from /releases/latest is refused.
    mode = "prerelease";
    const home4 = path.join(root, "home-pre");
    fs.mkdirSync(home4, { recursive: true });
    const pre = await runCliShAsync({ HOME: home4, HIDE_CLI_BASE_URL: baseUrl });
    assert.notEqual(pre.status, 0);
    assert.match(pre.stderr, /not a stable version/);
    assert.equal(fs.existsSync(path.join(home4, ".local", "bin")), false);
  } finally {
    if (server) await new Promise((resolve) => server.close(resolve));
    fs.rmSync(root, { recursive: true, force: true });
  }
});

posixTest("site/public/cli refuses Intel Macs and unsupported architectures cleanly", () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "hide-cli-arch-"));
  try {
    for (const [label, osOut, archOut, pattern] of [
      ["Intel Mac", "Darwin", "x86_64", /Intel Macs are not supported/],
      ["Linux mips64", "Linux", "mips64", /unsupported architecture/],
    ]) {
      const shimDir = path.join(root, label.replace(/\s+/g, "-"));
      const home = path.join(root, `home-${label.replace(/\s+/g, "-")}`);
      fs.mkdirSync(shimDir, { recursive: true });
      fs.mkdirSync(home, { recursive: true });
      fs.writeFileSync(
        path.join(shimDir, "uname"),
        `#!/bin/sh\nif [ "$1" = "-s" ]; then echo "${osOut}"; else echo "${archOut}"; fi\n`,
        { mode: 0o755 },
      );
      fs.writeFileSync(path.join(shimDir, "sysctl"), "#!/bin/sh\necho 0\n", { mode: 0o755 });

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
