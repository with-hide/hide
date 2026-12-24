import { describe, expect, it, vi } from "vitest";
import { ASK_ACTIVITY_CHANNEL, ASK_CARD_CHANNEL, ASK_CLOSE_CHANNEL, ASK_CONTINUE_CHANNEL, ASK_DRAWN_CHANNEL, ASK_END_PICKING_CHANNEL, ASK_FOLD_CHANNEL, ASK_GET_CHANNEL, ASK_HEIGHT_CHANNEL, ASK_MOVE_CHANNEL, ASK_OPEN_HIDE_CHANNEL, ASK_OPEN_PATH_CHANNEL, ASK_OPEN_SETTINGS_CHANNEL, ASK_PICK_CHANNEL, ASK_PROBE_PATHS_CHANNEL, ASK_RESIZE_CHANNEL, ASK_UPDATE_CHANNEL } from "../channel";
import type { HideAskBridge } from "../../../web/src/hostAsk";

type Listener = (event: unknown, value: unknown) => void;
/** What the preload exposed under which name, what it sent the main process, and the channels it listens to. */
const world = vi.hoisted(() => ({ name: "", api: null as unknown, sent: [] as unknown[][], invoked: [] as unknown[][], channels: new Map<string, Listener[]>() }));
vi.mock("electron", () => ({
  contextBridge: { exposeInMainWorld: (name: string, api: unknown) => Object.assign(world, { name, api }) },
  ipcRenderer: {
    on: (channel: string, listener: Listener) => world.channels.set(channel, [...(world.channels.get(channel) ?? []), listener]),
    removeListener: (channel: string, listener: Listener) => world.channels.set(channel, (world.channels.get(channel) ?? []).filter((each) => each !== listener)),
    send: (...args: unknown[]) => world.sent.push(args),
    invoke: (...args: unknown[]) => (world.invoked.push(args), Promise.resolve([])),
  },
}));

describe("the small window's preload", () => {
  it("exposes window.hideAsk with exactly the contract's calls, each on its own channel", async () => {
    await import("./ask");
    const api = world.api as HideAskBridge;
    expect(world.name).toBe("hideAsk");
    expect(Object.keys(api).sort()).toEqual([
      "activity", "card", "close", "drawn", "endPicking", "fold",
      ...(process.platform === "darwin" ? ["liveSpeech"] : []),
      "move", "onContinue", "onUpdate", "openHide", "openPath", "openSettings", "pick", "probePaths", "resize", "setHeight",
    ]);
    const box = { x: 20, y: 12, width: 382, height: 128, held: false };
    api.drawn("p1");
    api.endPicking();
    api.pick();
    api.close();
    api.fold();
    api.openHide();
    api.openSettings();
    api.card(box);
    api.setHeight(300);
    api.setHeight(Number.NaN);
    api.move("start");
    api.move("end");
    api.resize("start", "top-left");
    api.activity({ working: true, doing: null, asking: "desk:4:9", unread: false, thread: 4, about: 4, talking: true });
    api.openPath("/Users/me/guide.pdf");
    void api.probePaths(["/Users/me/guide.pdf"]);
    expect(world.invoked).toEqual([[ASK_PROBE_PATHS_CHANNEL, ["/Users/me/guide.pdf"]]]);
    expect(world.sent).toEqual([[ASK_DRAWN_CHANNEL, "p1"], [ASK_END_PICKING_CHANNEL], [ASK_PICK_CHANNEL], [ASK_CLOSE_CHANNEL], [ASK_FOLD_CHANNEL], [ASK_OPEN_HIDE_CHANNEL], [ASK_OPEN_SETTINGS_CHANNEL], [ASK_CARD_CHANNEL, box], [ASK_HEIGHT_CHANNEL, 300], [ASK_MOVE_CHANNEL, "start"], [ASK_MOVE_CHANNEL, "end"], [ASK_RESIZE_CHANNEL, "start", "top-left"], [ASK_ACTIVITY_CHANNEL, { working: true, doing: null, asking: "desk:4:9", unread: false, thread: 4, about: 4, talking: true }], [ASK_OPEN_PATH_CHANNEL, "/Users/me/guide.pdf"]]);
  });

  it("hands on only a conversation number the main window asked the window to continue", async () => {
    await import("./ask");
    const api = world.api as HideAskBridge;
    const heard: number[] = [];
    const stop = api.onContinue((thread) => heard.push(thread));
    const tell = (value: unknown) => world.channels.get(ASK_CONTINUE_CHANNEL)?.forEach((listener) => listener({}, value));
    tell(7);
    tell("7");
    tell(0);
    tell(2.5);
    expect(heard).toEqual([7]);
    stop();
    tell(8);
    expect(heard).toEqual([7]);
  });

  it("asks for the current state once it listens, and hands on only updates the contract reads", async () => {
    await import("./ask");
    const api = world.api as HideAskBridge;
    world.sent.length = 0;
    const heard: unknown[] = [];
    const stop = api.onUpdate((update) => heard.push(update));
    expect(world.sent).toEqual([[ASK_GET_CHANNEL]]);
    const tell = (value: unknown) => world.channels.get(ASK_UPDATE_CHANNEL)?.forEach((listener) => listener({}, value));
    const reading = { session: "p1", pick: 0, icon: null, preview: null, maxHeight: 640, tail: null, height: null, picking: true, folded: false, state: "reading", target: { kind: "window", app: "Chat", title: "Chat" }, bundle: null, failure: null };
    tell(reading);
    tell({ ...reading, state: "ready" });
    // A press starts with nothing picked: a target beside that says two things at once.
    const choosing = { ...reading, folded: true, state: "choosing", target: null };
    tell(choosing);
    tell({ ...choosing, target: reading.target });
    // An icon is a picture of the host's own making, never an address the page would fetch.
    tell({ ...reading, icon: "https://example.com/icon.png" });
    expect(heard).toEqual([reading, choosing]);
    stop();
    tell(reading);
    expect(heard).toHaveLength(2);
  });
});
