// Fetches the screen reader Ask with a hotkey runs (agent-desktop), exactly
// as contracts/agent-desktop.json pins it, for one system and architecture.
//
// Usage: node desktop/scripts/agent-desktop.mjs [--target <platform>-<arch>] [--out <folder>]
//
// The release archive is downloaded once into a cache keyed by its digest,
// refused unless its size and sha256 are the pinned ones, unpacked, and each
// listed file refused unless its sha256 is the pinned one; the files are then
// copied, executable, into `<folder>` (default: desktop/vendor/agent-desktop/
// <target>/, where the app run unpackaged finds them), replacing only those
// files and only once all are checked; a folder holding anything else is
// refused, and one already holding exactly the pinned files is left as it is. The folder's path is the
// last line printed. Any difference fails the script, naming what differed,
// so no build carries a reader it did not check. A target the pin has no
// entry for (Linux this round) is refused by name.

import { execFileSync } from "node:child_process";
import { Buffer } from "node:buffer";
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const contractFile = path.resolve(root, "..", "contracts", "agent-desktop.json");

const digest = (file) => crypto.createHash("sha256").update(fs.readFileSync(file)).digest("hex");

/** The pinned files of `target`, or a refusal naming why there are none. */
export function pinnedTarget(contract, target) {
  const entry = contract.targets?.[target];
  if (!entry) throw new Error(`contracts/agent-desktop.json pins no agent-desktop for ${target} (pinned: ${Object.keys(contract.targets ?? {}).join(", ")})`);
  for (const key of ["source_url", "sha256", "size", "files"]) if (!(key in entry)) throw new Error(`contracts/agent-desktop.json's ${target} has no ${key}`);
  return entry;
}

/** Whether `folder` holds exactly the pinned files. */
export function holdsPinned(folder, files) {
  return Object.entries(files).every(([name, sha]) => {
    const file = path.join(folder, name);
    return fs.statSync(file, { throwIfNoEntry: false })?.isFile() && digest(file) === sha;
  });
}

async function download(entry, cache) {
  const archive = path.join(cache, `${entry.sha256}.tar.gz`);
  if (fs.existsSync(archive) && digest(archive) === entry.sha256) return archive;
  const response = await fetch(entry.source_url, { redirect: "follow" });
  if (!response.ok) throw new Error(`agent-desktop download failed: ${response.status} ${entry.source_url}`);
  const bytes = Buffer.from(await response.arrayBuffer());
  if (bytes.length !== entry.size) throw new Error(`agent-desktop archive is ${bytes.length} bytes, pinned ${entry.size}`);
  const sha = crypto.createHash("sha256").update(bytes).digest("hex");
  if (sha !== entry.sha256) throw new Error(`agent-desktop archive sha256 is ${sha}, pinned ${entry.sha256}`);
  fs.mkdirSync(cache, { recursive: true });
  const staging = `${archive}.${process.pid}.tmp`;
  fs.writeFileSync(staging, bytes);
  fs.renameSync(staging, archive);
  return archive;
}

/**
 * The tar that unpacks: on Windows the system's own bsdtar by its full path
 * (`System32\tar.exe`, there since Windows 10 1803), never the first on PATH,
 * which on a runner is Git's GNU tar and reads any `C:\…` path, the archive's
 * or the destination's, as a remote host ("Cannot open"); elsewhere the
 * system's tar.
 */
export function tarProgram(platform = process.platform, systemRoot = process.env.SystemRoot) {
  return platform === "win32" ? path.win32.join(systemRoot || "C:\\Windows", "System32", "tar.exe") : "tar";
}

/** Unpacks a .tar.gz into `into`, run from `into` itself so no destination path is passed at all. */
export function extractArchive(archive, into) {
  execFileSync(tarProgram(), ["-xzf", path.resolve(archive)], { cwd: into, stdio: ["ignore", "ignore", "inherit"] });
}

/** Refuses an output folder holding anything but the reader's own files: the fetch replaces only those, never a folder's other contents. */
export function checkOutput(out, files) {
  const names = new Set(Object.keys(files));
  const present = fs.existsSync(out) ? fs.readdirSync(out) : [];
  const foreign = present.filter((name) => !names.has(name));
  if (foreign.length > 0) throw new Error(`${out} holds files that are not agent-desktop's (${foreign.slice(0, 5).join(", ")}); give an empty or agent-desktop-only folder`);
}

export async function fetchAgentDesktop(target, out) {
  const contract = JSON.parse(fs.readFileSync(contractFile, "utf8"));
  const entry = pinnedTarget(contract, target);
  checkOutput(out, entry.files);
  if (holdsPinned(out, entry.files)) return out;
  const archive = await download(entry, path.join(os.homedir(), ".cache", "hide", "agent-desktop"));
  const unpacked = fs.mkdtempSync(path.join(os.tmpdir(), "agent-desktop-"));
  try {
    // tar ships with macOS, Linux and Windows 10 and later.
    extractArchive(archive, unpacked);
    for (const [name, sha] of Object.entries(entry.files)) {
      const file = path.join(unpacked, name);
      if (!fs.existsSync(file)) throw new Error(`agent-desktop archive has no ${name}`);
      const found = digest(file);
      if (found !== sha) throw new Error(`agent-desktop ${name} sha256 is ${found}, pinned ${sha}`);
    }
    // Only once every file is checked are the old ones replaced, one by one, each through a rename in the same folder.
    fs.mkdirSync(out, { recursive: true });
    for (const name of Object.keys(entry.files)) {
      const staging = path.join(out, `.${name}.${process.pid}.tmp`);
      fs.copyFileSync(path.join(unpacked, name), staging);
      fs.chmodSync(staging, 0o755);
      fs.renameSync(staging, path.join(out, name));
    }
  } finally {
    fs.rmSync(unpacked, { recursive: true, force: true });
  }
  return out;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2);
  const option = (name) => {
    const at = args.indexOf(name);
    return at >= 0 ? args[at + 1] : undefined;
  };
  const target = option("--target") ?? `${process.platform}-${process.arch}`;
  const out = path.resolve(option("--out") ?? path.join(root, "vendor", "agent-desktop", target));
  console.log(await fetchAgentDesktop(target, out));
}
