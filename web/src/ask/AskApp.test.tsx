// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { AskBundle, AskUpdate, HideAskBridge } from "../hostAsk";
import { TooltipProvider } from "../components/ui/tooltip";
import { useShellStore } from "../store";
import { AskApp } from "./AskApp";

// Mission-156, E1 (the brief's decisions): the box has the keyboard at once with the pick as its chip; an empty Enter
// sends nothing; Enter sends to the bot's hotkey conversation and keeps the window for the answer; ⌘Enter sends and
// opens it in Hide, hiding the window; Esc hides it; the chip's × sends with no attachment; a new press brings a new
// chip. The host, the socket and the core are stood in for at their boundaries.

const calls = vi.hoisted(() => ({ sends: [] as unknown[], staged: [] as unknown[], dispatched: [] as unknown[] }));
vi.mock("../ws", async (original) => ({ ...(await original<typeof import("../ws")>()), connectShell: () => ({ dispatch: (event: unknown) => (calls.dispatched.push(event), true), sendBinary: () => undefined, open: () => true, close: () => undefined, drop: () => undefined }) }));
vi.mock("../deskThreadCall", async (original) => ({
  ...(await original<typeof import("../deskThreadCall")>()),
  configureDeskThreadCalls: () => null,
  callDeskThreads: async (call: { send?: unknown; read?: unknown }) => {
    if (call.send) {
      calls.sends.push(call.send);
      return { ok: true, value: { thread: 4 } };
    }
    return { ok: false, code: "thread_not_found" };
  },
}));
vi.mock("../attachments", async (original) => ({
  ...(await original<typeof import("../attachments")>()),
  stageDeskFiles: (files: unknown[]) => {
    calls.staged.push(files);
    return { request_id: "r", stages: files.map((_, index) => `r-${index}`) };
  },
}));

const bundle: AskBundle = {
  v: 1,
  kind: "window",
  unit: "point",
  capturedAt: 0,
  app: { name: "Slack", pid: 1 },
  window: { id: "w1", title: "#general", bounds: [0, 0, 800, 600], url: null },
  focus: null,
  pieces: [{ role: "text", text: "배포 몇 시?", depth: 0, bounds: null, visible: true }],
  elements: [],
  image: { mime: "image/jpeg", data: btoa("jpeg"), width: 10, height: 10, area: [0, 0, 10, 10], scale: 1 },
  completeness: { source: "accessibility", complete: true, lists: [], dropped: {}, text: "read", image: "captured" },
};
const ready = (session: string, app = "Slack"): AskUpdate => ({ session, picking: true, state: "ready", target: { kind: "window", app, title: "#general" }, bundle: { ...bundle, app: { name: app, pid: 1 } }, failure: null });

let push: (update: AskUpdate) => void = () => undefined;
let bridge: HideAskBridge & { endPicking: ReturnType<typeof vi.fn>; close: ReturnType<typeof vi.fn>; openHide: ReturnType<typeof vi.fn> };
let root: ReturnType<typeof createRoot> | null = null;
const saved = useShellStore.getState();

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  calls.sends = [];
  calls.staged = [];
  calls.dispatched = [];
  bridge = {
    onUpdate: (listener) => {
      push = listener;
      return () => undefined;
    },
    endPicking: vi.fn(),
    close: vi.fn(),
    openHide: vi.fn(),
    setHeight: () => undefined,
  };
  useShellStore.setState({ connection: "live" });
});
afterEach(async () => {
  if (root) await act(async () => root!.unmount());
  root = null;
  document.body.innerHTML = "";
  useShellStore.setState(saved, true);
  vi.unstubAllGlobals();
});

async function render(platform = "darwin") {
  const host = document.createElement("div");
  document.body.append(host);
  root = createRoot(host);
  await act(async () => root!.render(<TooltipProvider><AskApp bridge={bridge} platform={platform} /></TooltipProvider>));
}
const box = () => document.querySelector<HTMLTextAreaElement>("[data-desk-composer-input]")!;
async function type(text: string) {
  const setter = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!;
  await act(async () => {
    setter.call(box(), text);
    box().dispatchEvent(new Event("input", { bubbles: true }));
  });
}
async function press(key: string, over: KeyboardEventInit = {}) {
  await act(async () => {
    box().dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...over }));
  });
}

it("draws the pick as the box's chip and sends nothing on an empty Enter", async () => {
  await render();
  await act(async () => push(ready("p1")));
  expect(document.querySelector("[data-ask-target-name]")?.textContent).toBe("Slack · window");
  await press("Enter");
  await type("   ");
  await press("Enter");
  expect(calls.sends).toEqual([]);
  expect(bridge.endPicking).not.toHaveBeenCalled();
});

it("sends the words with the picture and the read to the hotkey conversation on Enter, and keeps the window for the answer", async () => {
  await render();
  await act(async () => push(ready("p1")));
  await type("이거 뭐야?");
  await press("Enter");
  expect(calls.sends).toHaveLength(1);
  expect(calls.sends[0]).toMatchObject({ bot: "hide", text: "이거 뭐야?", source: "hotkey", stages: ["r-0"] });
  expect((calls.sends[0] as { context: string }).context).toContain('"배포 몇 시?"');
  expect((calls.staged[0] as { name: string }[])[0]!.name).toBe("Slack · window.jpg");
  expect(bridge.endPicking).toHaveBeenCalledOnce();
  expect(bridge.close).not.toHaveBeenCalled();
  expect(box().value).toBe("");
  // The pick went with that message: the next one continues the conversation with nothing attached.
  expect(document.querySelector("[data-ask-target]")).toBeNull();
});

it("sends and opens the conversation in Hide on ⌘Enter, Ctrl+Enter off macOS, hiding the window", async () => {
  await render("linux");
  await act(async () => push(ready("p1")));
  await type("캘린더에 넣어줘");
  await press("Enter", { ctrlKey: true });
  expect(calls.sends[0]).toMatchObject({ text: "캘린더에 넣어줘", open: true });
  // Hide's main window is shown by the host, then the small window hides.
  expect(bridge.openHide).toHaveBeenCalledOnce();
  expect(bridge.close).toHaveBeenCalledOnce();
  expect(bridge.openHide.mock.invocationCallOrder[0]).toBeLessThan(bridge.close.mock.invocationCallOrder[0]!);
});

it("hides on Esc and keeps the words for the next press", async () => {
  await render();
  await act(async () => push(ready("p1")));
  await type("쓰던 글");
  await press("Escape");
  expect(bridge.close).toHaveBeenCalledOnce();
  expect(bridge.openHide).not.toHaveBeenCalled();
  expect(calls.sends).toEqual([]);
  await act(async () => push(ready("p2", "KakaoTalk")));
  expect(box().value).toBe("쓰던 글");
  expect(document.querySelector("[data-ask-target-name]")?.textContent).toBe("KakaoTalk · window");
});

it("sends with no attachment once the chip's × was pressed, until the next press", async () => {
  await render();
  await act(async () => push(ready("p1")));
  await act(async () => document.querySelector<HTMLElement>("[data-ask-target-remove]")!.click());
  expect(document.querySelector("[data-ask-target]")).toBeNull();
  await type("이어서");
  await press("Enter");
  expect(calls.sends[0]).toEqual({ bot: "hide", text: "이어서", mentions: [], source: "hotkey", intent: expect.any(String) });
  expect(calls.staged).toEqual([]);
});

it("sends a message pressed while the pick is read once the read ends", async () => {
  await render();
  await act(async () => push({ ...ready("p1"), state: "reading", bundle: null }));
  await type("뭐야");
  await press("Enter");
  expect(calls.sends).toEqual([]);
  expect(document.querySelector("[data-desk-composer-hint]")?.textContent).toBe("Sends once it is read");
  await act(async () => push(ready("p1")));
  expect(calls.sends[0]).toMatchObject({ text: "뭐야", stages: ["r-0"] });
});
