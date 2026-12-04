// @vitest-environment jsdom
// Pin and Unpin on the phone (with-hide/hide#3587): a root session's detail
// offers the pin only on a computer whose hello says it takes `session_pin`,
// and a press sends one message naming the session and the pin.
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import type { PhoneAgent, ServerFrame } from "./protocol";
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

function agent(over: Partial<PhoneAgent>): PhoneAgent {
  return { device_id: "local", pane_id: "w1:p1", root_pane_id: "w1:p1", group: "seen", mark: "asleep", wait: null, descendants_working: 0, agent_kind: "claude", title: "파서 나누기", place: null, device_label: null, changed_at_unix_ms: null, line: null, status_code: "sleeping", demand: "none", emphasized: false, holds_notification: false, ...over };
}

/** A phone paired and connected to a fake hided that takes pins when `pin` says so, with one agent listed and its detail open. */
async function openDetail(listed: PhoneAgent, pin: boolean) {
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
  await serve({ type: "hello", mac_name: "Mac", phone_id: "phone-a", name: null, vapid_public_key: "key", notifications: "off", ...(pin ? { pin: true } : {}) });
  await serve({ type: "agents", groups: [{ group: "seen", count: 1, rows: [{ kind: "agent", ...listed }] }], devices: [], interface_language: "en", color_theme: null });
  await act(async () => root.render(<App />));
  await act(async () => container.querySelector<HTMLElement>('[data-phone-agent="local|w1:p1"]')!.click());
  // Unmounting ends the connection's timers and socket too: a reconnect left running would open its socket in the next test's
  // page, which would then serve frames to it.
  const unmount = () =>
    act(async () => {
      root.unmount();
      connection.stop();
    });
  return { container, socket, serve, root, unmount };
}

afterEach(() => {
  vi.unstubAllGlobals();
});

it("pins a root session from its detail and unpins a pinned one", async () => {
  const { container, socket, unmount } = await openDetail(agent({}), true);
  try {
    const pin = container.querySelector<HTMLButtonElement>('[data-phone-pin="unpinned"]')!;
    expect(pin.getAttribute("aria-label")).toBe("Pin");
    await act(async () => pin.click());
    expect(socket.sent.filter((message) => message.type === "session_pin")).toEqual([
      { type: "session_pin", request_id: expect.any(String), device_id: "local", pane_id: "w1:p1", pinned: true },
    ]);
  } finally {
    await unmount();
  }
  const pinned = await openDetail(agent({ pinned_at_unix_ms: 5 }), true);
  try {
    const unpin = pinned.container.querySelector<HTMLButtonElement>('[data-phone-pin="pinned"]')!;
    expect(unpin.getAttribute("aria-label")).toBe("Unpin");
    await act(async () => unpin.click());
    expect(pinned.socket.sent.find((message) => message.type === "session_pin")?.pinned).toBe(false);
  } finally {
    await pinned.unmount();
  }
});

it("offers no pin on a computer that does not take it, nor on a delegated child", async () => {
  for (const [listed, pin] of [[agent({}), false], [agent({ root_pane_id: "w1:p0" }), true]] as const) {
    const { container, unmount } = await openDetail(listed, pin);
    try {
      expect(container.querySelector("[data-phone-pin]")).toBeNull();
    } finally {
      await unmount();
    }
  }
});
