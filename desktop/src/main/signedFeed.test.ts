// The signature an update must carry, with electron-updater itself under
// AppUpdates: only the network and the app it runs in are stood in for, so
// what these prove is what electron-updater is handed to download. The Windows
// updater is used on every system; the check is above what differs between them.
import { createHash, generateKeyPairSync } from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { NsisUpdater } from "electron-updater";
import { afterEach, describe, expect, it } from "vitest";
import { signUpdateInfo, UPDATE_PUBLIC_KEYS, requireUpdateKeys } from "../../../scripts/update-signature.mjs";
import type { HostLog } from "./log";
import { AppUpdates, type UpdaterLike } from "./updater";

/** The file every packaged app carries for electron-updater. */
const SHIPPED_CONFIG = path.resolve(__dirname, "..", "..", "resources", "app-update.yml");
const FEED = "http://127.0.0.1:8123/";
const NAME = { win32: "latest.yml", darwin: "latest-mac.yml", linux: process.arch === "x64" ? "latest-linux.yml" : `latest-linux-${process.arch}.yml` }[process.platform as "win32" | "darwin" | "linux"];

function keyPair() {
  const { publicKey, privateKey } = generateKeyPairSync("ed25519");
  return { spki: publicKey.export({ format: "der", type: "spki" }).toString("base64"), pem: privateKey.export({ format: "pem", type: "pkcs8" }).toString() };
}
const key = keyPair();

const installer = (version: string) => Buffer.from(`installer ${version}`);
const sha512 = (bytes: Buffer) => createHash("sha512").update(bytes).digest("base64");

/** The update file `desktop/scripts/installers.mjs` writes for `version`, naming `bytes`' digest. */
function updateInfo(version: string, bytes = installer(version)): string {
  const file = `hide-v${version}-windows-x64-setup.exe`;
  return [`version: ${version}`, "files:", `  - url: ${file}`, `    sha512: ${sha512(bytes)}`, `    size: ${bytes.length}`, `path: ${file}`, `sha512: ${sha512(bytes)}`, "releaseDate: '2026-12-24T00:00:00.000Z'", ""].join("\n");
}

const folders: string[] = [];
afterEach(() => { for (const folder of folders.splice(0)) fs.rmSync(folder, { recursive: true, force: true }); });

/** AppUpdates over a real electron-updater, reading `served` by file name. */
function app(served: Map<string, string>, options: { current?: string; release?: string } = {}) {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), "hide-signed-feed-"));
  folders.push(folder);
  const current = options.current ?? "0.4.0";
  const updater = new NsisUpdater(null, {
    version: current, name: "hide", isPackaged: true, appUpdateConfigPath: SHIPPED_CONFIG, userDataPath: folder, baseCachePath: folder,
    whenReady: async () => undefined, relaunch: () => undefined, quit: () => undefined, onQuit: () => undefined,
  });
  updater.logger = null;
  updater.disableDifferentialDownload = true;
  const read: string[] = [];
  const downloads: { file: string; sha512: string }[] = [];
  Object.assign(updater, { httpExecutor: {
    request: async (request: { path: string }) => {
      const name = path.posix.basename(request.path);
      read.push(name);
      const text = served.get(name);
      if (text === undefined) throw new Error(`HTTP 404 for ${name}`);
      return text;
    },
    download: async (url: URL, destination: string, wanted: { sha512: string }) => {
      downloads.push({ file: path.posix.basename(url.pathname), sha512: wanted.sha512 });
      fs.writeFileSync(destination, "downloaded");
    },
  } });
  const events: [string, Record<string, unknown>][] = [];
  const updates = new AppUpdates("windows", current, updater as unknown as UpdaterLike, {
    releases: async () => [{ tag_name: `v${options.release}`, draft: false, prerelease: false, assets: ["latest.yml", "latest.yml.sig", `hide-v${options.release}-windows-x64-setup.exe`].map((name) => ({ name, state: "uploaded", size: 512 })) }],
    now: () => 1, later: () => () => undefined, saveChoices: () => undefined,
  }, { event: (event: string, fields: Record<string, unknown> = {}) => events.push([event, fields]) } as unknown as HostLog, {
    prerelease: false, dismissed: null, feedOverride: options.release ? null : { url: FEED, publicKey: key.spki },
  });
  return { updates, updater, read, downloads, events, pending: () => fs.existsSync(path.join(folder, "hide-updater", "pending")) };
}

const signed = (text: string, pem = key.pem, name = NAME) => new Map([[NAME, text], [`${NAME}.sig`, signUpdateInfo(name, Buffer.from(text), pem)]]);

describe("an update's signature", () => {
  it("hands electron-updater exactly the file the signed update file names, from one read of it", async () => {
    const { updates, read, downloads } = app(signed(updateInfo("0.5.0")));
    await updates.check("operator");
    expect(updates.status().phase).toEqual({ kind: "ready", version: "0.5.0" });
    expect(downloads).toEqual([{ file: "hide-v0.5.0-windows-x64-setup.exe", sha512: sha512(installer("0.5.0")) }]);
    // A second read could answer other bytes than the ones checked.
    expect(read).toEqual([NAME, `${NAME}.sig`]);
  });

  it("refuses an update with no signature, another key's, another file's, or changed bytes, before anything is downloaded", async () => {
    const text = updateInfo("0.5.0");
    const good = signed(text);
    const cases: Record<string, Map<string, string>> = {
      missing: new Map([[NAME, text]]),
      "another key's": signed(text, keyPair().pem),
      "another file's": signed(text, key.pem, "latest-other.yml"),
      "a swapped installer digest": new Map([...good, [NAME, updateInfo("0.5.0", Buffer.from("evil"))]]),
      "not a signature": new Map([...good, [`${NAME}.sig`, "ok\n"]]),
    };
    for (const [name, served] of Object.entries(cases)) {
      const { updates, downloads, events, pending } = app(served);
      await updates.check("operator");
      expect(updates.status().phase, name).toEqual({ kind: "failed", stage: "check" });
      expect(events.at(-1)![0], name).toBe("update.check_failed");
      expect(downloads, name).toEqual([]);
      expect(pending(), name).toBe(false);
    }
  });

  it("keeps a ready update ready when the next release is not signed", async () => {
    const served = signed(updateInfo("0.5.0"));
    const { updates, downloads } = app(served);
    await updates.check("operator");
    served.set(NAME, updateInfo("0.6.0"));
    await updates.check("operator");
    expect(updates.status().phase).toEqual({ kind: "ready", version: "0.5.0" });
    expect(downloads).toHaveLength(1);
  });

  it("checks a release against the app's own keys, never a key from its environment", async () => {
    const { updates, downloads, events } = app(signed(updateInfo("0.5.0")), { release: "0.5.0" });
    await updates.check("operator");
    expect(updates.status().phase).toEqual({ kind: "failed", stage: "check" });
    expect(events.at(-1)![1].detail).toBe(`${NAME} is not signed with one of Hide's update keys`);
    expect(downloads).toEqual([]);
  });
});

describe("the file electron-updater ships with", () => {
  it("names no feed, so a check outside the signed one reads nothing", async () => {
    const { updater, read, downloads } = app(signed(updateInfo("0.5.0")));
    updater.on("error", () => undefined);
    await expect(updater.checkForUpdates()).rejects.toThrow("Unsupported provider");
    expect(read).toEqual([]);
    expect(downloads).toEqual([]);
  });
});

describe("the update keys this source ships", () => {
  // Red until the operator's two public keys are in scripts/update-signature.mjs: no release may be made without them.
  it("are two different Ed25519 keys, the one in use and the spare", () => {
    expect(() => requireUpdateKeys(UPDATE_PUBLIC_KEYS)).not.toThrow();
    // The private publisher reads a released source's keys from this file's text: a third, such as a retired one in a comment, stops the next release.
    const source = fs.readFileSync(path.resolve(__dirname, "../../../scripts/update-signature.mjs"), "utf8");
    expect(source.match(/MCowBQYDK2VwAyEA[A-Za-z0-9+/]{43}=/g)).toEqual([...UPDATE_PUBLIC_KEYS]);
  });
});
