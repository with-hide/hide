import { describe, expect, it, vi } from "vitest";
import { REMOTE_BROWSER_EVENT_CHANNEL, REMOTE_VIEWER_CHANNEL } from "../channel";

type Listener = (event: unknown, value: unknown) => void;
type Api = { onViewer(listener: (viewer: unknown) => void): void; browser: { onEvent(listener: (event: unknown) => void): () => void } };
/** What the preload exposed to the page, and the main process's channels it listens to. */
const world = vi.hoisted(() => ({ api: null as null | Api, channels: new Map<string, Listener[]>() }));
vi.mock("electron", () => ({
  contextBridge: { exposeInMainWorld: (_name: string, api: typeof world.api) => (world.api = api) },
  ipcRenderer: {
    on: (channel: string, listener: Listener) => world.channels.set(channel, [...(world.channels.get(channel) ?? []), listener]),
    removeListener: (channel: string, listener: Listener) => world.channels.set(channel, (world.channels.get(channel) ?? []).filter((each) => each !== listener)),
    removeAllListeners: () => undefined,
    send: () => undefined,
    invoke: () => Promise.resolve(),
  },
}));

describe("the remote screen's preload", () => {
  // The main process tells a page the showing window's name once it loaded,
  // which can be before the page's first listener (the operator's report on
  // candidate 5: Settings in a computer's screen read This Mac).
  it("hands the window's name told before the page listened to its later listener, then each change", async () => {
    await import("./remote");
    const tell = (viewer: unknown) => world.channels.get(REMOTE_VIEWER_CHANNEL)?.forEach((listener) => listener({}, viewer));
    tell({ language: "ko", name: "Windows PC" });

    const heard: unknown[] = [];
    world.api?.onViewer((viewer) => heard.push(viewer));
    expect(heard).toEqual([{ language: "ko", name: "Windows PC", display: null, buttons: null, bindings: null }]);

    // What the window's buttons cover of the page is handed on as told; the page reads it.
    const display = { agent_logo_mode: "shown", pane_turn_row_mode: "two_lines" };
    const bindings = { split_right: "command+shift+y" };
    tell({ language: "en", name: "Office PC", display, buttons: 21, bindings });
    tell({ language: "en", name: 7 });
    expect(heard).toEqual([
      { language: "ko", name: "Windows PC", display: null, buttons: null, bindings: null },
      { language: "en", name: "Office PC", display, buttons: 21, bindings },
    ]);
  });

  // The main process tells a new document its tile's keyboard once it is
  // ready (`BrowserViews.remoteDocumentReady`), which can be before the page
  // subscribes; a page that missed it would keep the keyboard it started with.
  it("hands the tile's keyboard told before the page listened to each later listener, and nothing else told earlier", async () => {
    await import("./remote");
    const tell = (event: unknown) => world.channels.get(REMOTE_BROWSER_EVENT_CHANNEL)?.forEach((listener) => listener({}, event));
    tell({ kind: "state", workspace: "w", id: "d" });
    tell({ kind: "window-focus", focused: true });

    const heard: unknown[] = [];
    const stop = world.api!.browser.onEvent((event) => heard.push(event));
    expect(heard).toEqual([{ kind: "window-focus", focused: true }]);

    tell({ kind: "window-focus", focused: false });
    stop();
    tell({ kind: "window-focus", focused: true });
    expect(heard).toEqual([{ kind: "window-focus", focused: true }, { kind: "window-focus", focused: false }]);

    const later: unknown[] = [];
    world.api!.browser.onEvent((event) => later.push(event));
    expect(later).toEqual([{ kind: "window-focus", focused: true }]);
  });
});
