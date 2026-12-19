import { describe, expect, it, vi } from "vitest";
import { LIVE_SPEECH_CHANNELS } from "../channel";

type Listener = (event: unknown, value: unknown) => void;
const world = vi.hoisted(() => ({ sent: [] as unknown[][], channels: new Map<string, Listener[]>() }));
vi.mock("electron", () => ({
  ipcRenderer: {
    on: (channel: string, listener: Listener) => world.channels.set(channel, [...(world.channels.get(channel) ?? []), listener]),
    removeListener: (channel: string, listener: Listener) => world.channels.set(channel, (world.channels.get(channel) ?? []).filter((each) => each !== listener)),
    send: (...args: unknown[]) => world.sent.push(args),
  },
}));

import { createLiveSpeechBridge } from "./liveSpeech";

describe("the live-speech preload bridge", () => {
  it("sends each live-speech call on its channel and validates events coming back", () => {
    world.sent.length = 0;
    const bridge = createLiveSpeechBridge(LIVE_SPEECH_CHANNELS);
    const pcm = new Uint8Array([1, 2, 3, 4]);
    bridge.prewarm?.("ko-KR");
    bridge.start("s1", "ko-KR");
    bridge.audio("s1", pcm);
    bridge.confirm("s1", 1200, 1);
    bridge.reset("s1", 2);
    bridge.stop("s1");
    expect(world.sent).toEqual([
      [LIVE_SPEECH_CHANNELS.prewarm, "ko-KR"],
      [LIVE_SPEECH_CHANNELS.start, "s1", "ko-KR"],
      [LIVE_SPEECH_CHANNELS.audio, "s1", pcm],
      [LIVE_SPEECH_CHANNELS.confirm, "s1", 1200, 1],
      [LIVE_SPEECH_CHANNELS.reset, "s1", 2],
      [LIVE_SPEECH_CHANNELS.stop, "s1"],
    ]);

    const heard: unknown[] = [];
    const off = bridge.onEvent((event) => heard.push(event));
    const tell = (value: unknown) => world.channels.get(LIVE_SPEECH_CHANNELS.event)?.forEach((fn) => fn({}, value));
    tell({ kind: "ready", session: "s1", locale: "ko-KR" });
    tell({ kind: "partial", session: "s1", text: "안녕", epoch: 1 });
    tell({ kind: "unavailable", session: "s1", reason: "permission_denied" });
    tell({ kind: "unavailable", session: "s1", reason: "busy" });
    tell({ kind: "unavailable", session: "s1", reason: "invalid_reason" });
    tell({ kind: "partial", session: "", text: "bad" });
    expect(heard).toEqual([
      { kind: "ready", session: "s1", locale: "ko-KR" },
      { kind: "partial", session: "s1", text: "안녕", epoch: 1 },
      { kind: "unavailable", session: "s1", reason: "permission_denied" },
      { kind: "unavailable", session: "s1", reason: "busy" },
    ]);
    off();
    tell({ kind: "partial", session: "s1", text: "after", epoch: 2 });
    expect(heard).toHaveLength(4);
  });
});
