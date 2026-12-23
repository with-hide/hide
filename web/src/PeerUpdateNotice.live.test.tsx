// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import { TooltipProvider } from "./components/ui/tooltip";
import type { UpdatePhase, UpdateStatus } from "./host";
import type { PairingView, Peer } from "./pairing";
import { PeerUpdateNotice } from "./PeerUpdateNotice";
import { useShellStore } from "./store";
import { blankPeer } from "./blankRows";

// issue 3786, on the computer another one updates while the two are connected. Its own file: the page
// subscribes to the update bridge once for its life (`updates.ts`), and `PeerUpdateNotice.test.tsx` holds that one.

vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });
afterEach(() => { document.body.innerHTML = ""; });

const peer = (over: Partial<Peer> = {}): Peer => ({ ...blankPeer(), key: "ab".repeat(32), device_id: "macbook", name: "MacBook", opens: null, opened_by: "active", connected: true, path: "direct", reason: null, update: null, ...over });
const idle: PairingView = { offer: null, asks: [], join: null, requests: [] };
const status = (phase: UpdatePhase, more: Partial<UpdateStatus> = {}): UpdateStatus => ({ phase, prerelease: false, installOnQuit: true, dismissed: null, required: false, ...more });
const notice = () => document.querySelector<HTMLElement>("[data-peer-update-notice]");

const sent: { kind: string; payload: Record<string, unknown> }[] = [];
const actions = createActions((event) => { sent.push(event as never); return true; });
const reports = () => sent.filter((event) => event.kind === "pairing_app_update").map((event) => event.payload);

it("tells its daemon how its app updates, and follows an ask made while connected with no notice", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const saved = useShellStore.getState();
  const show = (peers: Peer[], pid = 7) => act(async () => useShellStore.setState({ pairing: idle, daemon: { version: "1.3.2", pid, schema_version: 2 }, rest: { navigator: { devices: [], peers, guest_panes: [] }, ui_state: {} } } as never));
  try {
    let deliver: (next: UpdateStatus) => void = () => undefined;
    const bridge = { onStatus: vi.fn((listener: (next: UpdateStatus) => void) => { deliver = listener; listener(status({ kind: "idle", checkedAt: null })); return () => undefined; }), check: vi.fn(), restart: vi.fn(), setPrerelease: vi.fn(), dismiss: vi.fn() };
    window.hideHost = { kind: "electron", platform: "darwin", updates: bridge } as never;
    await show([peer()]);
    const app = createRoot(document.body.appendChild(document.createElement("div")));
    await act(async () => app.render(<TooltipProvider><PeerUpdateNotice actions={actions} /></TooltipProvider>));
    const phase = (next: UpdateStatus) => act(async () => deliver(next));

    // Its app's phase and whether it restarts with no one at it reach its daemon, and again on each move.
    expect(reports()).toEqual([{ phase: "idle", unattended: true }]);
    await phase(status({ kind: "failed", stage: "download" }));
    await phase(status({ kind: "off", reason: "location" }, { installOnQuit: true }));
    await phase(status({ kind: "idle", checkedAt: 1 }, { installOnQuit: false }));
    expect(reports().slice(1)).toEqual([
      { phase: "download_failed", unattended: true },
      { phase: "off", unattended: true },
      { phase: "idle", unattended: false },
    ]);
    // A daemon that started again knows nothing: it is told again.
    await show([peer()], 8);
    expect(reports()).toHaveLength(5);

    // The computer that opens this one asked while the two are connected: the app looks at once and restarts
    // into the release once it is ready, with no notice, since nothing is to be pressed here.
    await phase(status({ kind: "idle", checkedAt: 1 }));
    await show([peer({ update: "here_asked" })], 8);
    expect(bridge.check).toHaveBeenCalledTimes(1);
    expect(notice()).toBeNull();
    await phase(status({ kind: "ready", version: "1.4.1" }));
    expect(bridge.restart).toHaveBeenCalledTimes(1);
    expect(notice()).toBeNull();

    // Its installer failed before the app quit: the daemon hears it, which answers the ask, and nothing
    // restarts again on its own while the ask still shows.
    await phase(status({ kind: "ready", version: "1.4.1" }, { installFailed: "1.4.1" }));
    expect(reports().at(-1)).toEqual({ phase: "install_failed", unattended: true });
    expect(bridge.restart).toHaveBeenCalledTimes(1);
    await show([peer()], 8);
    // Asked again: one more restart, a new attempt that clears the failure.
    await show([peer({ update: "here_asked" })], 8);
    expect(bridge.restart).toHaveBeenCalledTimes(2);
    await phase(status({ kind: "ready", version: "1.4.1" }, { installFailed: null }));
    expect(reports().at(-1)).toEqual({ phase: "ready", unattended: true });
    await act(async () => app.unmount());
  } finally {
    delete window.hideHost;
    useShellStore.setState(saved, true);
  }
});
