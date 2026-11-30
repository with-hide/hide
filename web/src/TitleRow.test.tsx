// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import { TooltipProvider } from "./components/ui/tooltip";
import type { Peer } from "./pairing";
import { useShellStore } from "./store";
import { TitleRow } from "./TitleRow";
import { useUiStore } from "./ui";

// The shell's modules reach xterm, which asks jsdom for a canvas it lacks.
vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });
afterEach(() => { document.body.innerHTML = ""; });

const peer = (over: Partial<Peer> = {}): Peer => ({ key: "ab".repeat(32), device_id: "mini", name: "Mac-mini", opens: "active", opened_by: "active", connected: true, path: null, reason: null, update: null, ...over });
const own = { id: "local", kind: "local", state: "local", label: null, message: null, ssh_alias: null, agent_count: 0, test: null, host: { platform: "macos aarch64" } };

// The window's top row names the computer whose screen the window shows,
// by the one name the rail, the stage and that computer's page read
// (with-hide/hide issue 3081): while the screen opens, fails or stands aside, the
// row is all of the header the operator sees, and naming this window's own
// machine there (`This Mac`) said the opposite of what is shown.
it("names the computer whose screen the window shows by its one name, the one its rail tile shows, and this machine otherwise", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const shell = useShellStore.getState();
  const ui = useUiStore.getState();
  const name = () => document.querySelector("[data-sidebar-title-name]")?.textContent ?? null;
  const render = async () => {
    const root = createRoot(document.body.appendChild(document.createElement("div")));
    await act(async () => root.render(<TooltipProvider><TitleRow actions={createActions(() => true)} /></TooltipProvider>));
    return root;
  };
  try {
    window.hideHost = { kind: "electron", platform: "darwin", onWindowChrome: () => () => undefined } as never;
    // Two paired computers of one name, one of them a device the operator
    // switched and named `Studio` here (B36): each screen is named as its
    // rail tile names it, by the device row when there is one.
    const peers = [peer(), peer({ key: "cd".repeat(32), device_id: "studio", name: "Mac-mini" })];
    const studio = { ...own, id: "studio", kind: "ssh", state: "ready", label: "Studio", host: { platform: "macos aarch64" }, peer_key: "cd".repeat(32) };
    await act(async () => useShellStore.setState({ rest: { navigator: { devices: [own, studio], peers, focused_device_id: "local" } } } as never));
    const root = await render();
    expect(name()).toBe("This Mac");

    await act(async () => useUiStore.setState({ remoteScreen: "mini" }));
    expect(name()).toBe("Mac-mini");
    await act(async () => useUiStore.setState({ remoteScreen: "studio" }));
    expect(name()).toBe("Studio");

    // Renamed here, the header follows the pairing's name at once.
    await act(async () => useUiStore.setState({ remoteScreen: "mini" }));
    await act(async () => useShellStore.setState({ rest: { navigator: { devices: [own, studio], peers: [peer({ name: "Build box" }), peers[1]], focused_device_id: "local" } } } as never));
    expect(name()).toBe("Build box");

    // A pairing gone names nothing rather than this machine.
    await act(async () => useShellStore.setState({ rest: { navigator: { devices: [own], peers: [], focused_device_id: "local" } } } as never));
    expect(name()).not.toBe("This Mac");

    await act(async () => useUiStore.setState({ remoteScreen: null }));
    expect(name()).toBe("This Mac");
    await act(async () => root.unmount());
  } finally {
    useShellStore.setState(shell, true);
    useUiStore.setState(ui, true);
    delete (window as { hideHost?: unknown }).hideHost;
    vi.unstubAllGlobals();
  }
});
