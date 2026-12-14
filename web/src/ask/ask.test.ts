import { describe, expect, it } from "vitest";
import type { AskBundle, AskUpdate } from "../hostAsk";
import { askCall, askKey, bundleFiles, KEY_HINT_PRESSES, keyHintsFor, targetWords } from "./ask";

// Mission-156, E1 and E2 (the brief's decisions): ⌘Enter on macOS and Ctrl+Enter elsewhere opens Hide, Esc hides, the
// chip says `<app> · 창` or `<app> · 고른 영역`, and one send carries the words, the picture as its file and the
// bundle's lines as what the agent alone reads.

const key = (over: Partial<{ key: string; metaKey: boolean; ctrlKey: boolean; shiftKey: boolean; altKey: boolean; isComposing: boolean }>) => ({ key: "Enter", metaKey: false, ctrlKey: false, shiftKey: false, altKey: false, isComposing: false, keyCode: 13, ...over });

const bundle: AskBundle = {
  v: 1,
  kind: "region",
  unit: "point",
  capturedAt: 0, readAt: 0,
  app: { name: "Slack", pid: 1 },
  window: { id: "w1", title: "#general", bounds: [0, 0, 800, 600], frame: "visible", url: null },
  focus: null,
  pieces: [
    { role: "text", text: "배포 몇 시?", depth: 0, bounds: null, visible: true },
    { role: "group", text: " ", depth: 0, bounds: null, visible: true },
  ],
  elements: [],
  region: { screen: [0, 0, 10, 10], window: [0, 0, 10, 10] },
  image: { mime: "image/jpeg", data: btoa("jpeg"), width: 10, height: 10, area: [0, 0, 10, 10], scale: 1, source: "window", takenAt: 0, complete: true },
  completeness: { source: "accessibility", complete: true, lists: [], dropped: {}, text: "read", image: "captured" },
};
const update = (over: Partial<AskUpdate>): AskUpdate => ({ session: "s1", picking: true, state: "ready", target: { kind: "region", app: "Slack", title: "#general" }, bundle, failure: null, ...over });
const t = ((words: string, values?: Record<string, unknown>) => (values ? `${words}:${JSON.stringify(values)}` : words)) as never;

describe("askKey", () => {
  it("opens Hide with ⌘Enter on macOS and Ctrl+Enter on Windows and Linux, never the other modifier", () => {
    expect(askKey(key({ metaKey: true }), "darwin")).toBe("open");
    expect(askKey(key({ ctrlKey: true }), "darwin")).toBeNull();
    for (const platform of ["win32", "linux"]) {
      expect(askKey(key({ ctrlKey: true }), platform)).toBe("open");
      expect(askKey(key({ metaKey: true }), platform)).toBeNull();
    }
  });

  it("leaves plain Enter and Shift+Enter to the box, hides on Esc, and keeps an input method's keys", () => {
    expect(askKey(key({}), "darwin")).toBeNull();
    expect(askKey(key({ shiftKey: true, metaKey: true }), "darwin")).toBeNull();
    expect(askKey(key({ key: "Escape" }), "linux")).toBe("hide");
    expect(askKey(key({ key: "Escape", isComposing: true }), "darwin")).toBeNull();
    expect(askKey(key({ metaKey: true, isComposing: true }), "darwin")).toBeNull();
  });
});

describe("targetWords", () => {
  it("names a window or a picked area by its app, then what was read or why nothing was", () => {
    expect(targetWords(update({ state: "reading", bundle: null, target: { kind: "window", app: "Slack", title: "" } }), t)).toEqual({ name: 'ask.target.window:{"app":"Slack"}', detail: "ask.target.reading" });
    expect(targetWords(update({}), t)).toEqual({ name: 'ask.target.region:{"app":"Slack"}', detail: 'ask.target.read:{"count":1}' });
    expect(targetWords(update({ state: "failed", bundle: null, failure: "permission" }), t)).toMatchObject({ detail: "ask.target.failed", reason: "ask.target.permission" });
    expect(targetWords(update({ state: "failed", bundle: null, failure: "read" }), t).detail).toBe("ask.target.failed");
    expect(targetWords(update({ bundle: { ...bundle, completeness: { ...bundle.completeness, text: "unavailable" } } }), t).detail).toBe("ask.target.pictureOnly");
    expect(targetWords(update({ bundle: { ...bundle, image: null, completeness: { ...bundle.completeness, text: "unavailable" } } }), t).detail).toBe("ask.target.failed");
  });
});

describe("one send", () => {
  it("keeps the picture as the message's file, under a name no path or prompt misreads", () => {
    const [file] = bundleFiles(bundle, 'Slack · "a/b"');
    expect(file!.name).toBe("Slack · a b.jpg");
    expect(new TextDecoder().decode(file!.bytes)).toBe("jpeg");
    expect(bundleFiles({ ...bundle, image: null }, "x")).toEqual([]);
  });

  it("goes to the bot's hotkey conversation with the bundle's lines for its agent, and opens Hide only when asked", () => {
    const call = askCall({ bot: "hide", text: "이거 뭐야?", bundle, stages: ["r-0"], intent: "k", open: false });
    expect(call.send).toMatchObject({ bot: "hide", text: "이거 뭐야?", source: "hotkey", stages: ["r-0"], intent: "k" });
    expect(call.send.context).toContain('"배포 몇 시?"');
    expect(call.send).not.toHaveProperty("open");
    const bare = askCall({ bot: "hide", text: "이어서", bundle: null, stages: [], intent: "k2", open: true });
    expect(bare.send).toEqual({ bot: "hide", text: "이어서", mentions: [], source: "hotkey", intent: "k2", open: true });
  });
});

it("shows the keys under the box only for the first few presses", () => {
  const kept = new Map<string, string>();
  const storage = { getItem: (key: string) => kept.get(key) ?? null, setItem: (key: string, value: string) => void kept.set(key, value) };
  const shown = Array.from({ length: KEY_HINT_PRESSES + 2 }, () => keyHintsFor(storage));
  expect(shown).toEqual([...Array(KEY_HINT_PRESSES).fill(true), false, false]);
  expect(keyHintsFor(null)).toBe(true);
});
