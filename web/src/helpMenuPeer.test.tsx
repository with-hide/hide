// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import { DeviceRail } from "./components/device-rail";
import { HelpMenu } from "./components/help-menu";
import { AutoMatchRow } from "./settings/AboutTab";
import { TooltipProvider } from "./components/ui/tooltip";
import type { Peer, PeerHide } from "./pairing";
import type { SnapshotRest } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";
import { blankPeer } from "./blankRows";

// issue 3786: while this window shows a paired computer's screen, `?` Help is that computer's, led by what
// can be done about a Hide older than this one's; that computer's rail tile wears the amber dot and says its version.

vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });
afterEach(() => { document.body.innerHTML = ""; });

const KEY = "ab".repeat(32);

function world(hide: Partial<PeerHide> | null, over: Partial<Peer> = {}): SnapshotRest {
  const peer: Peer = { ...blankPeer(),
    key: KEY,
    device_id: "mini",
    name: "Mac-mini",
    opens: "active",
    opened_by: null,
    connected: true,
    path: "direct",
    reason: null,
    update: null,
    hide: hide === null ? undefined : { version: "1.3.2", older: true, takes: "auto", auto_match: false, tells: true, ...hide },
    ...over,
  };
  return {
    navigator: {
      focused_device_id: "local",
      devices: [
        { id: "local", label: "This Mac", kind: "local", state: "local", message: null },
        { id: "mini", label: "Mac-mini", kind: "remote", state: "ready", message: null, peer_key: KEY },
      ],
      peers: [peer],
      peer_work: [],
      notices: { items: [], tiles: [{ device: "local", needs_you: 0, done: 0 }, { device: "mini", needs_you: 0, done: 0 }] },
    },
    status: { remote: [] },
    ui_state: {},
  } as unknown as SnapshotRest;
}

const box = () => document.querySelector<HTMLElement>("[data-help-peer-update]");
const version = () => document.querySelector<HTMLElement>("[data-help-version]");
const trigger = () => document.querySelector<HTMLButtonElement>("[data-help-menu-trigger]")!;

it("is that computer's Help while its screen shows, and its tile says it needs an update", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const saved = useShellStore.getState();
  const sent: { kind: string; payload: Record<string, unknown> }[] = [];
  const actions = createActions((event) => { sent.push(event as never); return true; });
  const show = (rest: SnapshotRest, screen: string | null) => act(async () => {
    useShellStore.setState({ rest, daemon: { version: "1.4.1", pid: 1, schema_version: 2 }, connection: "live" } as never);
    useUiStore.setState({ remoteScreen: screen });
  });
  const open = async () => {
    await act(async () => { trigger().focus(); trigger().dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); });
  };
  const close = () => act(async () => { document.activeElement?.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })); });
  try {
    await show(world({}), "mini");
    const root = createRoot(document.body.appendChild(document.createElement("div")));
    await act(async () => root.render(<TooltipProvider><DeviceRail actions={actions} /><HelpMenu actions={actions} /></TooltipProvider>));

    // ① The tile wears the amber dot and its name says the version that needs an update.
    const tile = document.querySelector<HTMLElement>('[data-rail-tile="mini"]')!;
    expect(tile.querySelector('[data-rail-badge="update"]')).not.toBeNull();
    expect(tile.getAttribute("aria-label")).toContain("1.3.2 · needs an update");

    // ② `?` carries the amber dot and is Mac-mini's: its update, what it keeps, Update and the matching, its version.
    expect(document.querySelector('[data-help-update-dot="peer"]')).not.toBeNull();
    expect(trigger().getAttribute("aria-label")).toBe("Help · Mac-mini needs an update");
    await open();
    expect(box()?.dataset.helpPeerUpdate).toBe("update");
    expect(box()?.textContent).toContain("Mac-mini 1.3.2 → 1.4.1");
    expect(box()?.textContent).toContain("Agents and panes keep running");
    expect(version()?.textContent).toBe("Mac-mini · hide 1.3.2");
    await act(async () => document.querySelector<HTMLElement>("[data-help-peer-update-go]")!.click());
    await act(async () => document.querySelector<HTMLElement>("[data-help-peer-auto-match]")!.click());
    expect(sent.filter((event) => event.kind.startsWith("pairing_"))).toEqual([
      expect.objectContaining({ kind: "pairing_update", payload: { device: KEY } }),
      expect.objectContaining({ kind: "pairing_auto_match", payload: { device: KEY, on: true } }),
    ]);
    await close();

    // Asked: where it stands, with nothing to press; failed: why, and Update asks again.
    await show(world({}, { update: "there_asked" }), "mini");
    await open();
    expect(box()?.dataset.helpPeerUpdate).toBe("updating");
    expect(document.querySelector("[data-help-peer-update-go]")).toBeNull();
    await close();
    await show(world({}, { update: "update_download_failed" }), "mini");
    await open();
    expect(box()?.textContent).toContain("Not updated · the download failed");
    expect(document.querySelector("[data-help-peer-update-go]")?.textContent).toBe("Try again");
    await close();
    // No answer in its time: it says only that the update is not confirmed.
    await show(world({}, { update: "update_unconfirmed" }), "mini");
    await open();
    expect(box()?.textContent).toContain("Not confirmed · it did not answer in time");
    expect(box()?.textContent).not.toContain("Not updated");
    expect(document.querySelector("[data-help-peer-update-go]")?.textContent).toBe("Try again");
    await close();

    // ③ A build from source: no button, only the line saying to install it there.
    await show(world({ takes: "source", version: "1.3.2-main.abc" }), "mini");
    await open();
    expect(box()?.dataset.helpPeerUpdate).toBe("source");
    expect(box()?.textContent).toContain("Mac-mini 1.3.2-main.abc (built from source)");
    expect(box()?.textContent).toContain("Install it on that computer.");
    expect(document.querySelector("[data-help-peer-update-go]")).toBeNull();
    await close();

    // A computer as new as this one: no dot and no box, and Help is still its own.
    await show(world({ older: false, version: "1.4.1" }), "mini");
    expect(document.querySelector("[data-help-update-dot]")).toBeNull();
    expect(tile.querySelector("[data-rail-badge]")).toBeNull();
    await open();
    expect(box()).toBeNull();
    expect(version()?.textContent).toBe("Mac-mini · hide 1.4.1");
    await close();

    // A Hide this computer started there over SSH is this computer's to keep at its build (B23): no dot, no box.
    const kept = world({});
    (kept.navigator!.devices![1] as { switched?: boolean }).switched = true;
    await show(kept, "mini");
    expect(document.querySelector("[data-help-update-dot]")).toBeNull();
    expect(tile.querySelector("[data-rail-badge]")).toBeNull();
    await open();
    expect(box()).toBeNull();
    await close();

    // This computer's own screen: its own version, no box.
    await show(world({}), null);
    await open();
    expect(box()).toBeNull();
    expect(version()?.textContent).toBe("hide 1.4.1");
    await act(async () => root.unmount());
  } finally {
    useShellStore.setState(saved, true);
    useUiStore.setState({ remoteScreen: null });
    vi.unstubAllGlobals();
  }
});

it("keeps this computer matched from Settings › About, a row a build from source has not", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const saved = useShellStore.getState();
  const sent: { kind: string; payload: Record<string, unknown> }[] = [];
  const actions = createActions((event) => { sent.push(event as never); return true; });
  const own = (updates: { takes: "auto" | "manual" | "source"; auto_match: boolean } | null) =>
    act(async () => useShellStore.setState({ rest: { navigator: { devices: [], ...(updates ? { own_updates: updates } : {}) } } } as never));
  const toggle = () => document.querySelector<HTMLButtonElement>("[data-update-auto-match]");
  try {
    await own({ takes: "auto", auto_match: false });
    const root = createRoot(document.body.appendChild(document.createElement("div")));
    await act(async () => root.render(<AutoMatchRow actions={actions} />));
    expect(toggle()?.getAttribute("aria-checked")).toBe("false");
    expect(document.body.textContent).toContain("Keep matched to the computers that open this one");
    await act(async () => toggle()!.click());
    expect(sent).toEqual([expect.objectContaining({ kind: "pairing_auto_match_here", payload: { on: true } })]);
    // A choice kept while this computer's app cannot update now still shows, so it can be turned off.
    await own({ takes: "manual", auto_match: true });
    expect(toggle()?.getAttribute("aria-checked")).toBe("true");
    await own({ takes: "source", auto_match: false });
    expect(toggle()).toBeNull();
    await own(null);
    expect(toggle()).toBeNull();
    await act(async () => root.unmount());
  } finally {
    useShellStore.setState(saved, true);
    vi.unstubAllGlobals();
  }
});
