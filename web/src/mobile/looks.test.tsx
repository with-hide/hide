// @vitest-environment jsdom
// The phone's 볼 것 (docs/UI_BEHAVIOR.md, The phone app): the tab and its count, the list, a View opened by its id alone, its
// content put back from chunks, the states that are not content, and the reply that names what is on screen.
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { layOutConversation, watchResizes } from "../components/desk/thread-test-layout";
import type { LookRow, PhoneAgent, ServerFrame } from "./protocol";
import { pairOn, pairingPage } from "./pairingPage";

vi.hoisted(() => {
  HTMLCanvasElement.prototype.getContext = () => null;
});

// Each test loads the whole phone app afresh, which a loaded machine takes longer than the default 5 s to do.
vi.setConfig({ testTimeout: 30_000 });

class FakeSocket {
  static CONNECTING = 0;
  static OPEN = 1;
  static instances: FakeSocket[] = [];
  readyState = 1;
  sent: Record<string, unknown>[] = [];
  onopen: (() => void) | null = null;
  onmessage: ((event: { data: string }) => void) | null = null;
  onclose: (() => void) | null = null;
  onerror: (() => void) | null = null;
  constructor() {
    FakeSocket.instances.push(this);
  }
  send(data: string) {
    this.sent.push(JSON.parse(data) as Record<string, unknown>);
  }
  close() {}
}

const AGENT: PhoneAgent = { device_id: "local", pane_id: "w1:p1", root_pane_id: "w1:p1", group: "needs_you", mark: "look", wait: null, descendants_working: 0, agent_kind: "claude", title: "리뷰 반영", place: null, device_label: null, changed_at_unix_ms: null, line: null, status_code: "idle", demand: "none", emphasized: true, holds_notification: false };

const ROWS: LookRow[] = [
  { id: "v1", kind: "doc", name: "NOTES.md", unseen: true, at: Date.now() - 60_000 },
  { id: "v2", kind: "changes", name: "경로 구분자 수정", unseen: true, at: Date.now() - 120_000 },
  { id: "v3", kind: "image", name: "chart.png", unseen: false, at: Date.now() - 3_600_000 },
  { id: "v4", kind: "page", name: "랜딩 미리보기", unseen: false, at: Date.now() - 30_000, url: "http://localhost:5173/" },
];

/** A phone connected to a fake hided, with one agent whose row shows the 볼 것 mark, its detail opened from that row, and its Views listed. */
async function openLooks(rows: LookRow[] = ROWS) {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("WebSocket", FakeSocket);
  FakeSocket.instances = [];
  pairingPage();
  vi.resetModules();
  const { App } = await import("./App");
  const connection = await import("./connection");
  const container = document.createElement("div");
  const root = createRoot(container);
  await pairOn(connection);
  // This page's own socket, the only one: another would be a connection an earlier test left running.
  expect(FakeSocket.instances).toHaveLength(1);
  const socket = FakeSocket.instances[0]!;
  const serve = (frame: ServerFrame) => act(async () => socket.onmessage?.({ data: JSON.stringify(frame) }));
  await act(async () => socket.onopen?.());
  await serve({ type: "hello", mac_name: "Mac", phone_id: "phone-a", name: null, vapid_public_key: "key", notifications: "off" });
  await serve({ type: "agents", groups: [{ group: "needs_you", count: 1, rows: [{ kind: "agent", ...AGENT }] }], devices: [], interface_language: "en", color_theme: null });
  await act(async () => root.render(<App />));
  await act(async () => container.querySelector<HTMLElement>('[data-phone-agent="local|w1:p1"]')!.click());
  await serve({ type: "looks", device_id: "local", pane_id: "w1:p1", views: rows, omitted: 0 });
  const last = (type: string) => socket.sent.filter((message) => message.type === type).at(-1)!;
  const press = (selector: string) => act(async () => container.querySelector<HTMLElement>(selector)!.click());
  // Unmounting ends the connection's timers and socket too: a reconnect left running would open its socket in the next test's
  // page, which would then serve frames to it.
  const unmount = () =>
    act(async () => {
      root.unmount();
      connection.stop();
    });
  return { container, socket, serve, last, press, unmount };
}

const base64 = (text: string) => Buffer.from(text).toString("base64");

afterEach(() => {
  vi.unstubAllGlobals();
});

it("opens on 볼 것 from the `look` row, counts what is not seen, and splits the list into not seen and seen", async () => {
  const { container, socket, unmount } = await openLooks();
  try {
    expect(socket.sent.find((message) => message.type === "open")).toMatchObject({ type: "open", device_id: "local", pane_id: "w1:p1" });
    const tab = container.querySelector('[data-phone-view="looks"]')!;
    expect(tab.getAttribute("data-state")).toBe("active");
    expect(container.querySelector("[data-phone-looks-unseen]")!.textContent).toBe("2");
    expect([...container.querySelectorAll("[data-phone-look-group]")].map((group) => group.getAttribute("data-phone-look-group"))).toEqual(["unseen", "seen"]);
    expect(container.querySelector('[data-phone-look="v1"]')!.getAttribute("data-phone-look-unseen")).toBe("true");
    expect(container.querySelector('[data-phone-look="v3"]')!.getAttribute("data-phone-look-unseen")).toBe("false");
    // The tab that hided reads is not asked for: 볼 것 is the phone's own choice.
    expect(socket.sent.some((message) => message.type === "view")).toBe(false);
  } finally {
    await unmount();
  }
});

it("has no 볼 것 tab for an agent with no open Views, and shows the conversation instead", async () => {
  const { container, serve, unmount } = await openLooks([]);
  try {
    expect(container.querySelector('[data-phone-view="looks"]')).toBeNull();
    expect(container.querySelector("[data-phone-looks]")).toBeNull();
    // A View opened later brings the tab, and the list it is on does not move.
    await serve({ type: "looks", device_id: "local", pane_id: "w1:p1", views: ROWS, omitted: 0 });
    expect(container.querySelector('[data-phone-view="looks"]')).not.toBeNull();
  } finally {
    await unmount();
  }
});

it("asks for a View by its id alone, draws a Markdown document from its chunks, confirms each, and says it was seen once", async () => {
  const { container, serve, last, socket, press, unmount } = await openLooks();
  try {
    await press('[data-phone-look="v1"]');
    const open = last("look_open");
    // D-16: the request names the agent and the View's id, never a path.
    expect(Object.keys(open).sort()).toEqual(["device_id", "pane_id", "request_id", "type", "view_id"]);
    expect(open.view_id).toBe("v1");
    expect(container.querySelector('[data-phone-look-state="loading"]')).not.toBeNull();

    const text = "# 설치하기\n\n본문이에요.";
    const request_id = open.request_id as string;
    await serve({ type: "look_head", request_id, view_id: "v1", mode: "markdown", size: Buffer.byteLength(text), total: Buffer.byteLength(text), truncated: false, chunks: 1 });
    await serve({ type: "look_chunk", request_id, seq: 0, data: base64(text) });
    expect(last("look_ack")).toEqual({ type: "look_ack", request_id, seq: 0 });
    expect(socket.sent.some((message) => message.type === "look_seen")).toBe(false);
    await serve({ type: "look_end", request_id, view_id: "v1" });

    const body = container.querySelector('[data-phone-look-state="markdown"]')!;
    expect(body.textContent).toContain("설치하기");
    expect(body.textContent).toContain("본문이에요.");
    expect(socket.sent.filter((message) => message.type === "look_seen")).toEqual([{ type: "look_seen", device_id: "local", pane_id: "w1:p1", view_id: "v1" }]);
    // Doop 11: the View's name, then its kind, the agent that opened it and how long ago; a screen reader hears who opened it.
    const head = container.querySelector("[data-phone-viewing]")!;
    expect(head.querySelector("h1")!.textContent).toBe("NOTES.md");
    expect(head.querySelector("[data-phone-viewing-opener]")!.textContent).toBe("리뷰 반영");
    expect(head.querySelector(".sr-only")!.textContent).toBe("Opened by 리뷰 반영");
    expect(head.textContent).toMatch(/Document·.*리뷰 반영·1m$/);

    // A reply sent while looking carries the name of what is on screen in front (B30), and the quick keys are not offered. The
    // field says only what it is about, which no long name cuts (Doop 12), and a computer whose hello has no attachments offers no +.
    expect(container.querySelector("[data-phone-key]")).toBeNull();
    const field = container.querySelector<HTMLInputElement>("[data-phone-reply]")!;
    expect(field.placeholder).toBe("Reply about this file");
    expect(container.querySelector("[data-phone-attach]")).toBeNull();
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field, "표를 고쳐 줘");
      field.dispatchEvent(new Event("input", { bubbles: true }));
    });
    // The page is not attached to a document here, so a click on Send does not submit its form by itself.
    await act(async () => field.form!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true })));
    expect(last("input")).toMatchObject({ type: "input", text: "[NOTES.md] 표를 고쳐 줘" });
  } finally {
    await unmount();
  }
});

it("drops the frames of a read the phone gave up, and a chunk out of order fails the read", async () => {
  const { container, serve, last, press, unmount } = await openLooks();
  try {
    await press('[data-phone-look="v1"]');
    const stale = last("look_open").request_id as string;
    await press('[data-phone-back="looks"]');
    await press('[data-phone-look="v3"]');
    const current = last("look_open").request_id as string;
    expect(current).not.toBe(stale);

    // A head of the abandoned read does not start an assembly for the new one.
    await serve({ type: "look_head", request_id: stale, view_id: "v1", mode: "text", size: 3, total: 3, truncated: false, chunks: 1 });
    await serve({ type: "look_chunk", request_id: stale, seq: 0, data: base64("abc") });
    expect(container.querySelector('[data-phone-look-state="loading"]')).not.toBeNull();

    await serve({ type: "look_head", request_id: current, view_id: "v3", mode: "image", size: 400000, total: 400000, truncated: false, chunks: 5 });
    await serve({ type: "look_chunk", request_id: current, seq: 1, data: base64("x") });
    expect(container.querySelector('[data-phone-look-state="failed"]')).not.toBeNull();
  } finally {
    await unmount();
  }
});

it("lists the changed files with their counts and no code, and says when nothing changed", async () => {
  const { container, serve, last, press, unmount } = await openLooks();
  try {
    await press('[data-phone-look="v2"]');
    const request_id = last("look_open").request_id as string;
    await serve({
      type: "look_changes",
      request_id,
      view_id: "v2",
      files: [
        { path: "hide-platform/src/path.rs", status: "modified", added: 6, removed: 2, binary: false },
        { path: "docs/new.md", status: "added", added: 7, removed: 0, binary: false },
        { path: "src/fresh.ts", status: "untracked", added: null, removed: null, binary: false },
        { path: "assets/logo.png", status: "modified", added: null, removed: null, binary: true },
      ],
      count: 4,
      added: 13,
      removed: 2,
    });
    const body = container.querySelector('[data-phone-look-state="changes"]')!;
    expect(container.querySelector("[data-phone-look-files]")!.getAttribute("data-phone-look-files")).toBe("4");
    const row = (path: string) => body.querySelector(`[data-phone-look-file="${path}"]`)!.textContent ?? "";
    expect(row("hide-platform/src/path.rs")).toContain("hide-platform/src");
    expect(row("docs/new.md")).toContain("New file");
    // A file Git does not track yet shows no number, as on the desktop, and is no binary (B14).
    expect(row("src/fresh.ts")).toContain("New file");
    expect(row("src/fresh.ts")).not.toMatch(/Binary|\+0/);
    expect(row("assets/logo.png")).toContain("Binary");
    expect(body.textContent).toContain("See the code on your Mac");
    expect(container.querySelector("pre")).toBeNull();
    expect(last("look_seen")).toMatchObject({ view_id: "v2" });

    await press('[data-phone-back="looks"]');
    await press('[data-phone-look="v2"]');
    await serve({ type: "look_changes", request_id: last("look_open").request_id as string, view_id: "v2", files: [], count: 0, added: 0, removed: 0 });
    expect(container.querySelector("[data-phone-look-empty]")!.textContent).toContain("Nothing has changed");
  } finally {
    await unmount();
  }
});

/** The change list on screen as the store holds it, with the lines asked of its files. */
async function changesOnScreen() {
  const { lookOn } = await import("./store");
  const content = lookOn()!.look!.content;
  if (content.state !== "changes") throw new Error(`the View is ${content.state}`);
  return content;
}

const LIST = (request_id: string): ServerFrame => ({
  type: "look_changes", request_id, view_id: "v2", count: 3, added: 2, removed: 0,
  files: ["a.ts", "b.ts", "logo.png"].map((path) => ({ path, status: "modified", added: 1, removed: 0, binary: false })),
});
const HUNK = "@@ -1,0 +1,1 @@\n+one\n";

it("asks for changed files' lines one at a time by their place in the list, and keeps each beside the list", async () => {
  const { socket, serve, last, press, unmount } = await openLooks();
  const { openLookFile } = await import("./connection");
  const asked = () => socket.sent.filter((message) => message.type === "look_code");
  try {
    await serve({ type: "hello", mac_name: "Mac", phone_id: "phone-a", name: null, vapid_public_key: "key", notifications: "off", look_code: true });
    await press('[data-phone-look="v2"]');
    const list = last("look_open").request_id as string;
    await serve(LIST(list));
    await act(async () => { openLookFile(1); openLookFile(0); openLookFile(2); openLookFile(7); });
    // The computer sends one read at a time, so the others wait; a place outside the list asks nothing.
    expect(asked()).toHaveLength(1);
    expect(asked()[0]).toEqual({ type: "look_code", request_id: expect.any(String), device_id: "local", pane_id: "w1:p1", view_id: "v2", list, file: 1 });
    const answer = async (hunks: string) => {
      const request_id = last("look_code").request_id as string;
      const size = hunks.length;
      await serve({ type: "look_head", request_id, view_id: "v2", mode: "diff", size, total: size, truncated: false, chunks: 1 });
      await serve({ type: "look_chunk", request_id, seq: 0, data: base64(hunks) });
      await serve({ type: "look_end", request_id, view_id: "v2" });
    };
    await answer(HUNK);
    expect((await changesOnScreen()).code[1]).toMatchObject({ state: "code", lines: [{ kind: "hunk" }, { kind: "added", newLine: 1 }] });
    expect(asked().map((message) => message.file)).toEqual([1, 0]);
    await answer(HUNK);
    await serve({ type: "look_result", request_id: last("look_code").request_id as string, view_id: "v2", state: "binary" });
    expect((await changesOnScreen()).code[2]).toEqual({ state: "binary" });
    // What is held is not asked again.
    await act(async () => { openLookFile(0); openLookFile(2); });
    expect(asked()).toHaveLength(3);
    expect(socket.sent.filter((message) => message.type === "look_open")).toHaveLength(1);
  } finally {
    await unmount();
  }
});

it("goes on to the next file when one's lines arrive broken", async () => {
  const { serve, last, press, unmount } = await openLooks();
  const { openLookFile } = await import("./connection");
  try {
    await serve({ type: "hello", mac_name: "Mac", phone_id: "phone-a", name: null, vapid_public_key: "key", notifications: "off", look_code: true });
    await press('[data-phone-look="v2"]');
    await serve(LIST(last("look_open").request_id as string));
    await act(async () => { openLookFile(0); openLookFile(1); openLookFile(2); });
    const head = (over: { size: number; chunks: number }): ServerFrame => ({ type: "look_head", request_id: last("look_code").request_id as string, view_id: "v2", mode: "diff", total: over.size, truncated: false, ...over });
    // A head that contradicts itself, then a chunk out of order: no end follows either.
    await serve(head({ size: 5, chunks: 0 }));
    expect(last("look_code")).toMatchObject({ file: 1 });
    await serve(head({ size: 5, chunks: 1 }));
    await serve({ type: "look_chunk", request_id: last("look_code").request_id as string, seq: 3, data: base64("abc") });
    expect(last("look_code")).toMatchObject({ file: 2 });
    expect((await changesOnScreen()).code).toEqual({ 0: { state: "failed" }, 1: { state: "failed" }, 2: { state: "loading" } });
  } finally {
    await unmount();
  }
});

it("reads the list again when the computer no longer holds it, and fails only the lines a lost connection cut off", async () => {
  const { socket, serve, last, press, unmount } = await openLooks();
  const { openLookFile } = await import("./connection");
  try {
    await serve({ type: "hello", mac_name: "Mac", phone_id: "phone-a", name: null, vapid_public_key: "key", notifications: "off", look_code: true });
    await press('[data-phone-look="v2"]');
    const first = last("look_open").request_id as string;
    await serve(LIST(first));
    await act(async () => openLookFile(0));
    await serve({ type: "look_result", request_id: last("look_code").request_id as string, view_id: "v2", state: "list_changed" });
    const second = last("look_open").request_id as string;
    expect(second).not.toBe(first);
    await serve(LIST(second));
    await act(async () => openLookFile(0));
    expect(last("look_code")).toMatchObject({ list: second, file: 0 });
    socket.readyState = 3;
    await act(async () => socket.onclose?.());
    const held = await changesOnScreen();
    expect(held.files).toHaveLength(3);
    expect(held.code).toEqual({ 0: { state: "failed" } });
  } finally {
    await unmount();
  }
});

it("asks an older computer, whose hello names no lines, for none, and keeps the usage only a newer one sends", async () => {
  const { socket, serve, last, press, unmount } = await openLooks();
  const { openLookFile } = await import("./connection");
  const { usePhone } = await import("./store");
  try {
    await press('[data-phone-look="v2"]');
    await serve(LIST(last("look_open").request_id as string));
    await act(async () => openLookFile(0));
    expect(socket.sent.some((message) => message.type === "look_code")).toBe(false);
    expect((await changesOnScreen()).code).toEqual({});
    expect(usePhone.getState().usage).toBeNull();
    const usage = { preferences: { pinned: [{ agent: "claude", window: "weekly" as const }], hidden: [] }, agents: [{ agent: "claude", limits: { state: "loading" as const } }] };
    await serve({ type: "usage", ...usage });
    expect(usePhone.getState().usage).toEqual(usage);
  } finally {
    await unmount();
  }
});

it("says a View is not open any more, and a failed read starts over under a new request with 다시", async () => {
  const { container, serve, last, press, socket, unmount } = await openLooks();
  try {
    await press('[data-phone-look="v1"]');
    await serve({ type: "look_result", request_id: last("look_open").request_id as string, view_id: "v1", state: "closed" });
    expect(container.querySelector('[data-phone-look-state="closed"]')!.textContent).toBe("This result was closed on the computer");
    // Closed is closed: reading it again cannot open it.
    expect(container.querySelector("[data-phone-look-retry]")).toBeNull();
    // Nothing was shown, so nothing is seen.
    expect(socket.sent.some((message) => message.type === "look_seen")).toBe(false);

    await press('[data-phone-back="looks"]');
    await press('[data-phone-look="v3"]');
    const first = last("look_open").request_id as string;
    await serve({ type: "look_result", request_id: first, view_id: "v3", state: "failed" });
    // Away from the Mac there is nothing to ask again: 다시 waits for the connection.
    const { patch } = await import("./store");
    await act(async () => patch({ connected: false }));
    expect(container.querySelector<HTMLButtonElement>("[data-phone-look-retry]")!.disabled).toBe(true);
    await act(async () => patch({ connected: true }));
    await press("[data-phone-look-retry]");
    const retried = last("look_open");
    expect(retried.view_id).toBe("v3");
    expect(retried.request_id).not.toBe(first);
    expect(container.querySelector('[data-phone-look-state="loading"]')).not.toBeNull();
  } finally {
    await unmount();
  }
});

it("over 볼 것 and a View, an agent that left the list is said to be no longer listed, quietly, its View still reads, and the terminal keeps its words", async () => {
  const { container, serve, last, press, unmount } = await openLooks();
  try {
    // The agent ended: the list no longer holds it, while its Views stay open on the computer.
    await serve({ type: "agents", groups: [], devices: [], interface_language: "en", color_theme: null });
    const line = () => container.querySelector<HTMLElement>('[role="status"][data-phone-rows-state]');
    expect(line()!.textContent).toBe("This agent is no longer in the list. Replies can't be sent.");
    expect(line()!.dataset.phoneAgentUnlisted).toBe("true");
    expect(line()!.className).toContain("text-muted-foreground");

    await press('[data-phone-look="v1"]');
    const request_id = last("look_open").request_id as string;
    const text = "본문이에요.";
    await serve({ type: "look_head", request_id, view_id: "v1", mode: "text", size: Buffer.byteLength(text), total: Buffer.byteLength(text), truncated: false, chunks: 1 });
    await serve({ type: "look_chunk", request_id, seq: 0, data: base64(text) });
    await serve({ type: "look_end", request_id, view_id: "v1" });
    expect(container.querySelector('[data-phone-look-state="text"]')!.textContent).toContain(text);
    expect(line()!.textContent).toBe("This agent is no longer in the list. Replies can't be sent.");
    expect(container.querySelector<HTMLInputElement>("[data-phone-reply]")!.disabled).toBe(true);

    // The terminal says what became of the terminal.
    await press('[data-phone-back="looks"]');
    // The tab's trigger takes the press on its mouse-down, as a finger's tap starts.
    await act(async () => container.querySelector('[data-phone-view="terminal"]')!.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0 })));
    expect(container.querySelector('[data-phone-view="terminal"]')!.getAttribute("data-state")).toBe("active");
    expect(line()!.textContent).toBe("This pane is no longer open.");
    expect(line()!.dataset.phoneAgentUnlisted).toBeUndefined();
  } finally {
    await unmount();
  }
});

it("says a computer turned a read away with nothing to retry, and that updating it helps only an older one's gone agent", async () => {
  const { container, serve, last, press, socket, unmount } = await openLooks();
  try {
    for (const [state, update] of [["gone", true], ["refused", false]] as const) {
      await press('[data-phone-look="v1"]');
      await serve({ type: "look_result", request_id: last("look_open").request_id as string, view_id: "v1", state });
      const body = container.querySelector('[data-phone-look-state="refused"]')!;
      expect(body.querySelector('[role="status"]')!.textContent).toBe("This computer won't open it on the phone");
      expect(body.textContent!.includes("Update Hide on the computer to open it on the phone")).toBe(update);
      expect(container.querySelector("[data-phone-look-retry]")).toBeNull();
      await press('[data-phone-back="looks"]');
    }
    // Nothing of it was drawn, so it stays unseen.
    expect(socket.sent.some((message) => message.type === "look_seen")).toBe(false);
  } finally {
    await unmount();
  }
});

it("names what the phone cannot show: a page's address, a binary, an image past its cap, an unreachable device", async () => {
  const { container, serve, last, press, socket, unmount } = await openLooks();
  try {
    const answer = async (id: string, state: ServerFrame & { type: "look_result" }) => {
      await press(`[data-phone-look="${id}"]`);
      await serve({ ...state, request_id: last("look_open").request_id as string });
    };
    const seen = () => socket.sent.filter((message) => message.type === "look_seen").map((message) => message.view_id);
    await answer("v1", { type: "look_result", request_id: "", view_id: "v1", state: "other" });
    expect(container.querySelector('[data-phone-look-state="other"]')!.textContent).toContain("Open it on your Mac");
    // A PDF or an image past its cap was opened and its name drawn: it is seen too (B24, D-15).
    expect(seen()).toEqual(["v1"]);
    await press('[data-phone-back="looks"]');
    await answer("v3", { type: "look_result", request_id: "", view_id: "v3", state: "too_large" });
    expect(container.querySelector('[data-phone-look-state="too_large"]')!.textContent).toContain("See it on your Mac");
    expect(seen()).toEqual(["v1", "v3"]);
    await press('[data-phone-back="looks"]');
    await answer("v2", { type: "look_result", request_id: "", view_id: "v2", state: "device_unreachable" });
    expect(container.querySelector('[data-phone-look-state="device_unreachable"]')!.textContent).toContain("isn't connected");
    // Nothing of it was drawn, so it stays unseen.
    expect(seen()).toEqual(["v1", "v3"]);
  } finally {
    await unmount();
  }
});

it("says why a file outside the project cannot be read, with nothing to retry, and seen only once its reason is all there is (Doop 10, 12)", async () => {
  const { container, serve, last, press, socket, unmount } = await openLooks();
  try {
    const seen = () => socket.sent.filter((message) => message.type === "look_seen").map((message) => message.view_id);
    const reasons = [
      ["grant_expired", "Hide can't open this file anymore", "Open it again on the Mac to see it here"],
      ["file_replaced", "This file was replaced", "It became a link or a folder after the agent opened it"],
      ["no_window", "The Hide app isn't open on the Mac", "Files outside the project show while the Mac app is open"],
    ] as const;
    for (const [state, title, reason] of reasons) {
      await press('[data-phone-look="v1"]');
      await serve({ type: "look_result", request_id: last("look_open").request_id as string, view_id: "v1", state });
      const body = container.querySelector(`[data-phone-look-state="${state}"]`)!;
      expect(body.querySelector('[role="status"]')!.textContent).toBe(title);
      expect(body.textContent).toContain(reason);
      expect(container.querySelector("[data-phone-look-retry]")).toBeNull();
      await press('[data-phone-back="looks"]');
    }
    // With no desktop app the file may be read later, so it is not seen yet; the other two are.
    expect(seen()).toEqual(["v1", "v1"]);
  } finally {
    await unmount();
  }
});

it("says why a page's screen cannot be taken when the operator can act on it: no desktop app, another computer, a page the app has not drawn", async () => {
  const { container, serve, last, press, socket, unmount } = await openLooks();
  try {
    const seen = () => socket.sent.filter((message) => message.type === "look_seen").map((message) => message.view_id);
    for (const [reason, words] of [
      ["no_window", "The Hide app isn't open on the Mac"],
      ["window_elsewhere", "It's on another computer's screen"],
      ["not_drawn", "Show this page on the Mac once to see it here"],
      // A reason a later computer sends that this bundle does not know is the plain sentence.
      ["a_later_reason", "The screen can't be fetched right now"],
    ] as const) {
      // The first answer is to opening the page, each later one to a refresh.
      await press(container.querySelector("[data-phone-look-refresh]") ? "[data-phone-look-refresh]" : '[data-phone-look="v4"]');
      await serve({ type: "look_result", request_id: last("look_open").request_id as string, view_id: "v4", state: "page", url: "http://localhost:5173/", reason: reason as "no_window" });
      const body = container.querySelector('[data-phone-look-state="page"]')!;
      expect(body.querySelector("[data-phone-look-address]")!.textContent).toBe("http://localhost:5173/");
      expect(body.querySelector('[role="status"]')!.textContent).toBe(words);
      // A page with a reason has nothing drawn yet that the Mac could not give later, so it stays unseen; the plain sentence is seen, as before.
      expect(seen()).toEqual(reason === "a_later_reason" ? ["v4"] : []);
    }
  } finally {
    await unmount();
  }
});

// A JPEG's first bytes, which is all the phone reads to know what an image is.
const JPEG = Buffer.from([0xff, 0xd8, 0xff, 0xe0, 1, 2, 3, 4]).toString("base64");

it("draws a page's screenshot with its address, the device and its age, and a refresh takes it again while the old one stays (B20)", async () => {
  const { container, serve, last, press, socket, unmount } = await openLooks();
  try {
    await press('[data-phone-look="v4"]');
    const first = last("look_open");
    // The page is asked for by its View id alone (D-16), like any other View.
    expect(Object.keys(first).sort()).toEqual(["device_id", "pane_id", "request_id", "type", "view_id"]);
    const taken = Date.now() - 20_000;
    await serve({ type: "look_head", request_id: first.request_id as string, view_id: "v4", mode: "page", size: 8, total: 8, truncated: false, chunks: 1, url: "http://localhost:5173/", taken_at: taken, taken_by: "local" });
    await serve({ type: "look_chunk", request_id: first.request_id as string, seq: 0, data: JPEG });
    await serve({ type: "look_end", request_id: first.request_id as string, view_id: "v4" });

    const body = container.querySelector('[data-phone-look-state="shot"]')!;
    expect(body.querySelector('[data-phone-look-address]')!.textContent).toBe("http://localhost:5173/");
    expect(body.querySelector<HTMLImageElement>("[data-phone-look-shot]")!.src).toMatch(/^data:image\/jpeg;base64,/);
    // `local` is the paired Mac, called by the name it announced.
    expect(body.querySelector("[data-phone-look-taken]")!.textContent).toMatch(/^Taken on Mac · \d+s ago$/);
    expect(last("look_seen")).toMatchObject({ view_id: "v4" });

    // Refresh asks again under a new request; the screen on view stays until the answer comes.
    await press("[data-phone-look-refresh]");
    const again = last("look_open");
    expect(again.view_id).toBe("v4");
    expect(again.request_id).not.toBe(first.request_id);
    expect(container.querySelector("[data-phone-look-shot]")).not.toBeNull();
    expect(container.querySelector<HTMLButtonElement>("[data-phone-look-refresh]")!.disabled).toBe(true);
    // A late frame of the first request changes nothing.
    await serve({ type: "look_result", request_id: first.request_id as string, view_id: "v4", state: "failed" });
    expect(container.querySelector("[data-phone-look-shot]")).not.toBeNull();

    await serve({ type: "look_result", request_id: again.request_id as string, view_id: "v4", state: "page", url: "http://localhost:5173/" });
    expect(container.querySelector("[data-phone-look-shot]")).toBeNull();
    expect(socket.sent.filter((message) => message.type === "look_open")).toHaveLength(2);
  } finally {
    await unmount();
  }
});

it("says a page's screen cannot be taken with its address alone, keeps refresh pressable, and holds it back without a connection (B21, B45)", async () => {
  const { container, serve, last, press, unmount } = await openLooks();
  try {
    await press('[data-phone-look="v4"]');
    await serve({ type: "look_result", request_id: last("look_open").request_id as string, view_id: "v4", state: "page", url: "http://localhost:5173/" });
    const body = container.querySelector('[data-phone-look-state="page"]')!;
    expect(body.querySelector("[data-phone-look-address]")!.textContent).toBe("http://localhost:5173/");
    expect(body.textContent).toContain("The screen can't be fetched right now");
    expect(container.querySelector("[data-phone-look-shot]")).toBeNull();
    const refresh = () => container.querySelector<HTMLButtonElement>("[data-phone-look-refresh]")!;
    expect(refresh().disabled).toBe(false);

    const { patch } = await import("./store");
    await act(async () => patch({ connected: false }));
    expect(refresh().disabled).toBe(true);
    await act(async () => patch({ connected: true }));

    // It can be taken the next time: the same button asks again.
    await press("[data-phone-look-refresh]");
    expect(last("look_open").view_id).toBe("v4");
  } finally {
    await unmount();
  }
});

it("draws an HTML file in a sandboxed frame of its own, handing it the document only once that frame says it is ready", async () => {
  const html: LookRow = { id: "v5", kind: "html", name: "mockup.html", unseen: true, at: Date.now() - 10_000 };
  const { container, serve, last, press, unmount } = await openLooks([...ROWS, html]);
  try {
    expect(container.querySelector('[data-phone-look="v5"]')!.textContent).toContain("HTML page");
    await press('[data-phone-look="v5"]');
    const request = last("look_open").request_id as string;
    const page = '<!doctype html><h1>안녕</h1><img src="data:image/png;base64,AAAA">';
    const bytes = new TextEncoder().encode(page);
    await serve({ type: "look_head", request_id: request, view_id: "v5", mode: "html", size: bytes.length, total: bytes.length, truncated: false, chunks: 1 });
    await serve({ type: "look_chunk", request_id: request, seq: 0, data: Buffer.from(bytes).toString("base64") });
    await serve({ type: "look_end", request_id: request, view_id: "v5" });

    // A frame has a window only in a document.
    document.body.append(container);
    const frame = container.querySelector<HTMLIFrameElement>('[data-phone-look-state="html"] iframe[data-phone-look-html]')!;
    // Scripts run, but in an origin of their own: no allow-same-origin, no top navigation, no popups.
    expect(frame.getAttribute("sandbox")).toBe("allow-scripts");
    expect(frame.getAttribute("src")).toBe("look-frame.html");
    expect(frame.title).toBe("mockup.html");
    const handed = vi.spyOn(frame.contentWindow!, "postMessage");
    // Another window saying it is ready gets nothing, and neither does the frame saying anything else.
    await act(async () => window.dispatchEvent(new MessageEvent("message", { data: "hide-look-ready", source: window })));
    await act(async () => window.dispatchEvent(new MessageEvent("message", { data: "hello", source: frame.contentWindow })));
    expect(handed).not.toHaveBeenCalled();
    await act(async () => window.dispatchEvent(new MessageEvent("message", { data: "hide-look-ready", source: frame.contentWindow })));
    expect(handed).toHaveBeenCalledExactlyOnceWith({ type: "hide-look-document", html: page }, "*");
    expect(last("look_seen")).toMatchObject({ view_id: "v5" });
  } finally {
    container.remove();
    await unmount();
  }
});

it("says an HTML file too large to fold in is a page to see on the Mac", async () => {
  const html: LookRow = { id: "v5", kind: "html", name: "mockup.html", unseen: true, at: Date.now() - 10_000 };
  const { container, serve, last, press, unmount } = await openLooks([...ROWS, html]);
  try {
    await press('[data-phone-look="v5"]');
    await serve({ type: "look_result", request_id: last("look_open").request_id as string, view_id: "v5", state: "too_large" });
    expect(container.querySelector('[data-phone-look-state="too_large"]')!.textContent).toContain("The page is large. See it on your Mac.");
  } finally {
    await unmount();
  }
});

// mission-135 tray-phone: the conversation is the desktop's, tray included. Over the reply bar stand the questions its session
// put to the operator (× only on a computer that takes it), the Views not looked at yet, a press opening one full screen on 볼 것,
// and what it still runs, a running child opening that child's detail; a computer that sends none of it draws no tray.
describe("the tray over the conversation's reply bar", () => {
  beforeEach(() => {
    watchResizes();
    layOutConversation();
  });
  afterEach(() => vi.restoreAllMocks());

  const turn = { phase: "working" as const, started_at_unix_ms: Date.now() - 90_000, left: { background: 0, children: 0, subagents: 0 } };
  const child: PhoneAgent = { ...AGENT, pane_id: "w1:p2", root_pane_id: "w1:p1", group: "working", mark: "going", title: "테스트 돌리기", status_code: "working", turn };
  const asking: PhoneAgent = { ...AGENT, open_asks: [{ id: "q1", text: "배포 전에 테스트를 다시 돌릴까요?", at_unix_ms: Date.now() - 30_000 }], children_working: 1, children: [child] };
  const conversation = { type: "conversation", device_id: "local", pane_id: "w1:p1", state: "ok", mode: "reset", before: null, running: null, messages: [{ id: 1, who: "agent", text: "배포 전에 테스트를 다시 돌릴까요?", truncated: false, at_ms: Date.now() - 30_000 }] } satisfies ServerFrame;

  it("lists the questions, the Views to look at and what still runs, and opens each where the desktop's row goes", async () => {
    const { container, serve, last, press, unmount } = await openLooks();
    try {
      await serve({ type: "agents", groups: [{ group: "needs_you", count: 1, rows: [{ kind: "agent", ...asking }] }], devices: [], interface_language: "en", color_theme: null });
      await serve(conversation);
      // A tab is a Radix tab, chosen on the press's mousedown.
      await act(async () => container.querySelector('[data-phone-view="conversation"]')!.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0 })));
      const tray = () => container.querySelector<HTMLElement>("footer [data-desk-thread-asks]")!;
      expect(tray().querySelector("[data-desk-thread-ask-words]")!.textContent).toBe("배포 전에 테스트를 다시 돌릴까요?");
      expect(tray().querySelector("[data-desk-thread-ask-dismiss]")).toBeNull();
      expect(tray().querySelector("[data-tray-views]")!.getAttribute("data-tray-views")).toBe("2");
      expect(tray().querySelector('[data-running-kind="session"]')!.textContent).toContain("테스트 돌리기");
      // A View pressed in the tray opens full screen on 볼 것, asked by its id alone.
      await press("footer [data-tray-views-head]");
      await press('footer [data-desk-view-row="v1"]');
      expect(last("look_open")).toMatchObject({ pane_id: "w1:p1", view_id: "v1" });
      expect(container.querySelector("[data-phone-viewing]")!.getAttribute("data-phone-viewing")).toBe("NOTES.md");
    } finally {
      await unmount();
    }
  });

  it("answers a question from the reply bar and puts one away, on a computer that takes it", async () => {
    const { container, serve, last, press, unmount } = await openLooks([]);
    try {
      // A form sends only in the document.
      document.body.append(container);
      await serve({ type: "hello", mac_name: "Mac", phone_id: "phone-a", name: null, vapid_public_key: "key", notifications: "off", answer: true, session_ask_fold: true });
      await serve({ type: "agents", groups: [{ group: "needs_you", count: 1, rows: [{ kind: "agent", ...asking }] }], devices: [], interface_language: "en", color_theme: null });
      await serve(conversation);
      await press("footer [data-desk-thread-ask-answer]");
      expect(container.querySelector("footer [data-answer-band]")!.textContent).toContain("배포 전에 테스트를 다시 돌릴까요?");
      const field = container.querySelector<HTMLTextAreaElement>("[data-phone-reply]")!;
      await act(async () => {
        Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!.call(field, "Yes");
        field.dispatchEvent(new Event("input", { bubbles: true }));
      });
      await press("[data-phone-send]");
      expect(last("input")).toMatchObject({ pane_id: "w1:p1", text: "> [Replied to a question] 배포 전에 테스트를 다시 돌릴까요?\n\nYes" });
      // The tray steps aside while the field has the keyboard.
      await act(async () => field.blur());
      await press("footer [data-desk-thread-ask-dismiss]");
      expect(last("session_ask_fold")).toEqual({ type: "session_ask_fold", device_id: "local", pane_id: "w1:p1", id: "q1", status: "dismissed" });
      expect(container.querySelector("footer [data-answer-band]")).toBeNull();
    } finally {
      container.remove();
      await unmount();
    }
  });

  it("opens a running child's detail from the tray", async () => {
    const { serve, last, press, unmount } = await openLooks([]);
    try {
      await serve({ type: "agents", groups: [{ group: "needs_you", count: 1, rows: [{ kind: "agent", ...asking }] }], devices: [], interface_language: "en", color_theme: null });
      await serve(conversation);
      await press('footer [data-running-kind="session"]');
      expect(last("open")).toMatchObject({ device_id: "local", pane_id: "w1:p2" });
    } finally {
      await unmount();
    }
  });

  // Review round 1, F2: past the phone's 300 messages no page before is read, and the line says the cap.
  it("says the 300-message cap at the conversation's top and reads no page before it", async () => {
    const { container, serve, unmount } = await openLooks([]);
    try {
      const messages = Array.from({ length: 300 }, (_, at) => ({ id: at + 10, who: "agent" as const, text: `turn ${at}`, truncated: false, at_ms: Date.now() - (300 - at) * 1_000 }));
      await serve({ ...conversation, messages, before: 9 });
      expect(container.querySelector("[data-phone-message-limit]")?.textContent).toBe("You can view the latest 300 messages");
      expect(container.querySelector("[data-phone-conversation]")!.getAttribute("data-phone-older")).toBe("capped");
    } finally {
      await unmount();
    }
  });

  it("hides the tray while the reply field has focus so the keyboard leaves room for the conversation", async () => {
    const { container, serve, unmount } = await openLooks([]);
    document.body.appendChild(container);
    try {
      await serve({ type: "agents", groups: [{ group: "needs_you", count: 1, rows: [{ kind: "agent", ...asking }] }], devices: [], interface_language: "en", color_theme: null });
      await serve(conversation);
      expect(container.querySelector("footer [data-desk-thread-asks]")).not.toBeNull();
      const input = container.querySelector<HTMLInputElement>("[data-phone-reply]")!;
      await act(async () => { input.focus(); });
      expect(container.querySelector("footer [data-desk-thread-asks]")).toBeNull();
      await act(async () => { input.blur(); });
      expect(container.querySelector("footer [data-desk-thread-asks]")).not.toBeNull();
    } finally {
      await unmount();
      container.remove();
    }
  });

  it("draws no tray for a computer that sends no question, no View and nothing running", async () => {
    const { container, serve, unmount } = await openLooks([]);
    try {
      await serve(conversation);
      expect(container.querySelector("[data-phone-conversation]")).not.toBeNull();
      expect(container.querySelector("[data-desk-thread-asks]")).toBeNull();
    } finally {
      await unmount();
    }
  });
});
