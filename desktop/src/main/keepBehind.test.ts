import path from "node:path";
import { describe, expect, it } from "vitest";
import type { BrowserWindow } from "electron";
import { keepBehind } from "./keepBehind";

const window = (handle: number) => ({ getNativeWindowHandle: () => Buffer.from([handle]) }) as unknown as BrowserWindow;

describe("keeping Hide behind a pressed window", () => {
  it("loads the compiled part once on macOS and tells each window, and does nothing elsewhere", () => {
    for (const platform of ["darwin", "win32", "linux"] as const) {
      const loads: string[] = [];
      const told: number[] = [];
      const keep = keepBehind(platform, "/app/dist", { event: () => undefined }, (file) => (loads.push(file), { standApart: (handle: Buffer) => (told.push(handle[0]!), true) }));
      keep(window(1));
      keep(window(2));
      expect([platform, loads, told]).toEqual(platform === "darwin" ? [platform, [path.join("/app/dist", "hide-window.node")], [1, 2]] : [platform, [], []]);
    }
  });

  // A press on such a window then brings Hide in front, as before the part: the log says why, and nothing breaks.
  it("logs a part that cannot load, once, and a window that refuses it, and makes every window all the same", () => {
    const logged: string[] = [];
    const log = { event: (_name: string, fields: Record<string, string>) => void logged.push(fields.reason!) };
    const missing = keepBehind("darwin", "/app/dist", log, () => {
      throw new Error("gone");
    });
    missing(window(1));
    missing(window(2));
    const refused = keepBehind("darwin", "/app/dist", log, () => ({ standApart: () => false }));
    refused(window(3));
    expect(logged).toEqual(["load", "window"]);
  });
});
