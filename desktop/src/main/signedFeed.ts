// Where electron-updater reads an update from, with the signature checked
// inside that read: a provider of its own, so the bytes whose signature was
// checked are the bytes electron-updater then takes the version, the file
// names and their sha512 from. There is no second fetch to compare with.
//
// The check comes before electron-updater holds any update, so an unsigned
// one is a failed check: nothing is downloaded, and an update that was ready
// stays ready. Every system reads its feed here, with no way to skip it.

import type { AppUpdater, ResolvedUpdateFileInfo, UpdateInfo } from "electron-updater";
import { parseUpdateInfo, Provider, resolveFiles, type ProviderRuntimeOptions } from "electron-updater/out/providers/Provider";
import { requireSignedUpdateInfo, signatureName } from "../../../scripts/update-signature.mjs";

type CustomPublishOptions = Extract<Exclude<Parameters<AppUpdater["setFeedURL"]>[0], string>, { provider: "custom" }>;

/** A folder holding an update file, its signature and the files it names; an update there must be signed with one of `publicKeys`. */
export type SignedFeed = { provider: "custom"; updateProvider: typeof SignedProvider; url: string; publicKeys: readonly string[] };

export function signedFeed(url: string, publicKeys: readonly string[]): SignedFeed {
  return { provider: "custom", updateProvider: SignedProvider, url, publicKeys };
}

export class SignedProvider extends Provider<UpdateInfo> {
  private readonly base: URL;
  private readonly publicKeys: readonly string[];

  constructor(options: CustomPublishOptions, _updater: AppUpdater, runtime: ProviderRuntimeOptions) {
    super(runtime);
    const { url, publicKeys } = options as SignedFeed;
    this.base = new URL(url.endsWith("/") ? url : `${url}/`);
    this.publicKeys = publicKeys;
  }

  async getLatestVersion(): Promise<UpdateInfo> {
    const name = `${this.getDefaultChannelName()}.yml`;
    const url = new URL(name, this.base);
    const text = await this.read(url);
    const signature = await this.read(new URL(signatureName(name), this.base));
    requireSignedUpdateInfo(name, Buffer.from(text, "utf8"), signature, this.publicKeys);
    return parseUpdateInfo(text, name, url);
  }

  resolveFiles(info: UpdateInfo): ResolvedUpdateFileInfo[] {
    return resolveFiles(info, this.base);
  }

  private async read(url: URL): Promise<string> {
    const text = await this.httpRequest(url);
    if (text === null) throw new Error(`${url.pathname} is empty`);
    return text;
  }
}
