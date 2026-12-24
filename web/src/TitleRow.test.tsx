// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import { TooltipProvider } from "./components/ui/tooltip";
import type { Peer } from "./pairing";
import type { RemoteScreenState, WindowChrome } from "./host";
import { RemoteStage } from "./RemoteStage";
import { useShellStore } from "./store";
import { TitleRow } from "./TitleRow";
import { useUiStore } from "./ui";
import { blankPeer } from "./blankRows";

// The shell's modules reach xterm, which asks jsdom for a canvas it lacks.
vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });
afterEach(() => { document.body.innerHTML = ""; });

const peer = (over: Partial<Peer> = {}): Peer => ({ ...blankPeer(), key: "ab".repeat(32), device_id: "mini", name: "Mac-mini", opens: "active", opened_by: "active", connected: true, path: null, reason: null, update: null, ...over });
const own = { id: "local", kind: "local", state: "local", label: null, message: null, ssh_alias: null, agent_count: 0, test: null, host: { platform: "macos aarch64" } };

// Both rows belong to real shell components: the desktop boundary reports a
// loaded page, while DOM overlays and a lost link make it stand aside.
it.each([false, true])("leaves only the drag strip while a computer's screen draws, and restores the row whenever it stands aside (fullscreen=%s)", async (fullscreen) => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} });
  let frame: FrameRequestCallback | null = null;
  vi.stubGlobal("requestAnimationFrame", (callback: FrameRequestCallback) => { frame = callback; return 1; });
  vi.stubGlobal("cancelAnimationFrame", () => { frame = null; });
  const shell = useShellStore.getState();
  const ui = useUiStore.getState();
  let report: ((state: RemoteScreenState) => void) | undefined;
  let root = createRoot(document.body.appendChild(document.createElement("div")));
  const actions = createActions(() => true);
  const row = () => document.querySelector<HTMLElement>("[data-title-row]")!;
  const controls = (present: boolean) => {
    expect(row().querySelector("[data-sidebar-switch]") !== null).toBe(present);
    expect(row().querySelector("[data-sidebar-title-name]")?.textContent ?? null).toBe(present ? "Mac-mini" : null);
    expect(row().classList.contains("window-drag")).toBe(true);
    expect(row().getAttribute("data-traffic-lights")).toBe(fullscreen ? "false" : "true");
  };
  const draw = () => act(async () => root.render(<TooltipProvider><TitleRow actions={actions} /><RemoteStage actions={actions} /></TooltipProvider>));
  const tell = (state: RemoteScreenState["state"]) => act(async () => report!({ device: "mini", state }));
  const place = () => act(async () => { const next = frame; frame = null; next?.(0); });
  try {
    window.hideHost = {
      kind: "electron", platform: "darwin",
      onWindowChrome: (listener: (chrome: WindowChrome) => void) => { listener({ trafficLights: true, fullscreen }); return () => undefined; },
      remoteScreens: { show: () => undefined, onState: (listener: typeof report) => { report = listener; return () => { report = undefined; }; } },
    } as never;
    await act(async () => {
      useShellStore.setState({ rest: { navigator: { devices: [own], peers: [peer()], focused_device_id: "local" } } } as never);
      useUiStore.setState({ remoteScreen: "mini" });
    });
    await draw();
    controls(true); // Opening keeps the chosen computer's name.
    await tell("failed");
    controls(true);
    await tell("shown");
    controls(false);

    // Renaming an already drawn computer updates its page, without opening
    // a new one or flashing the stage's loading words underneath it.
    await act(async () => useShellStore.setState({ rest: { navigator: { devices: [own], peers: [peer({ name: "Studio" })], focused_device_id: "local" } } } as never));
    expect(document.querySelector("[data-remote-stage]")?.textContent).toBe("");
    expect(row().querySelector("[data-sidebar-switch]")).toBeNull();
    await act(async () => useShellStore.setState({ rest: { navigator: { devices: [own], peers: [peer()], focused_device_id: "local" } } } as never));
    await tell("shown");

    // A stage can leave without a final host event; the surviving row returns.
    await act(async () => root.render(<TooltipProvider><TitleRow actions={actions} /></TooltipProvider>));
    controls(true);
    await draw();
    await tell("shown");
    controls(false);

    // A load starting again must bring the window's own row back.
    await tell("opening");
    controls(true);
    await tell("shown");
    controls(false);

    const cover = document.createElement("div");
    cover.setAttribute("role", "dialog");
    cover.getBoundingClientRect = () => ({ left: 0, top: 0, width: 100, height: 100 } as DOMRect);
    await act(async () => { document.body.appendChild(cover); });
    await place();
    controls(true); // Covered: the native page stands aside without a host state event.
    expect(document.querySelector("[data-remote-stage]")?.textContent).toBe("");
    expect(document.querySelector("[data-remote-stage] [role=status]")).toBeNull();
    await tell("shown");
    controls(true); // A late loaded report cannot draw a covered view.
    await act(async () => { cover.remove(); });
    await place();
    await tell("shown");
    controls(false);

    await tell("failed"); // A native view can end while the last peer snapshot stays connected.
    controls(true);
    expect(document.querySelector("[data-remote-stage]")?.getAttribute("data-remote-state")).toBe("not_connected");
    await tell("opening");
    controls(true);
    await tell("shown");
    controls(false);

    await act(async () => useShellStore.setState({ rest: { navigator: { devices: [own], peers: [peer({ connected: false })], focused_device_id: "local" } } } as never));
    controls(true); // Link down, even with the previous page still reported as shown.

    await act(async () => root.unmount());
    await act(async () => useShellStore.setState({ rest: { navigator: { devices: [own], peers: [peer()], focused_device_id: "local" } } } as never));
    root = createRoot(document.body.appendChild(document.createElement("div")));
    await draw();
    controls(true); // A remounted stage has not drawn a native page yet.
    await tell("shown");
    controls(false);
    await act(async () => useShellStore.setState({ rest: { navigator: { devices: [own], peers: [], focused_device_id: "local" } } } as never));
    expect(document.querySelector("[data-sidebar-title-name]")?.textContent).toBe("This Mac");
    expect(row().querySelector("[data-sidebar-switch]")).not.toBeNull();
    expect(useUiStore.getState().remoteScreenState).toBeNull();
    expect(useUiStore.getState().remoteScreenView).toBeNull();
  } finally {
    // Each component's subscription and observers end before globals return.
    await act(async () => root.unmount());
    useShellStore.setState(shell, true);
    useUiStore.setState(ui, true);
    delete (window as { hideHost?: unknown }).hideHost;
    vi.unstubAllGlobals();
  }
});

it("never takes a stale shown page for This Mac or a different chosen computer", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const shell = useShellStore.getState();
  const ui = useUiStore.getState();
  const root = createRoot(document.body.appendChild(document.createElement("div")));
  try {
    await act(async () => {
      useShellStore.setState({ rest: { navigator: { devices: [own], peers: [peer(), peer({ device_id: "studio", key: "cd".repeat(32), name: "Studio" })], focused_device_id: "local" } } } as never);
      useUiStore.setState({ remoteScreen: null, remoteScreenState: { device: "mini", state: "shown" }, remoteScreenView: { device: "mini", key: peer().key, rect: { x: 0, y: 0, width: 800, height: 600 } } });
    });
    await act(async () => root.render(<TooltipProvider><TitleRow actions={createActions(() => true)} /></TooltipProvider>));
    const name = () => document.querySelector("[data-sidebar-title-name]")?.textContent;
    expect(name()).toBe("This Mac");
    expect(document.querySelector("[data-sidebar-switch]")).not.toBeNull();
    await act(async () => useUiStore.setState({ remoteScreen: "studio" }));
    expect(name()).toBe("Studio");
    await act(async () => useUiStore.setState({ remoteScreenState: { device: "studio", state: "shown" } }));
    expect(name()).toBe("Studio"); // A report alone cannot place a different page.
    await act(async () => useUiStore.setState({ remoteScreenView: { device: "studio", key: "cd".repeat(32), rect: { x: 0, y: 0, width: 800, height: 600 } } }));
    expect(document.querySelector("[data-sidebar-switch]")).toBeNull();
    await act(async () => useUiStore.setState({ remoteScreen: "mini" }));
    expect(name()).toBe("Mac-mini");
  } finally {
    await act(async () => root.unmount());
    useShellStore.setState(shell, true);
    useUiStore.setState(ui, true);
    vi.unstubAllGlobals();
  }
});

it("keeps the chosen computer's row in a browser tab that draws no native screen", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const shell = useShellStore.getState();
  const ui = useUiStore.getState();
  const root = createRoot(document.body.appendChild(document.createElement("div")));
  try {
    delete (window as { hideHost?: unknown }).hideHost;
    await act(async () => {
      useShellStore.setState({ rest: { navigator: { devices: [own], peers: [peer()], focused_device_id: "local" } } } as never);
      useUiStore.setState({ remoteScreen: "mini" });
    });
    await act(async () => root.render(<TooltipProvider><TitleRow actions={createActions(() => true)} /><RemoteStage actions={createActions(() => true)} /></TooltipProvider>));
    expect(document.querySelector("[data-sidebar-switch]")).not.toBeNull();
    expect(document.querySelector("[data-sidebar-title-name]")?.textContent).toBe("Mac-mini");
    expect(document.querySelector("[data-title-row]")?.getAttribute("data-traffic-lights")).toBe("false");
  } finally {
    await act(async () => root.unmount());
    useShellStore.setState(shell, true);
    useUiStore.setState(ui, true);
    vi.unstubAllGlobals();
  }
});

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

// Another computer's screen in this window is a view that starts after this
// window's rail, under the window's buttons: the page draws its own top row
// there, and only the window knows how much of the view's left end those
// buttons cover. The page starts its row past the width the window says,
// where This Mac's row starts, and as before when the window says none (a
// desktop app of an earlier build, or a system without the buttons).
it("starts another computer's top row past the width the showing window says its buttons cover, and as before when it says none", async () => {
  vi.resetModules();
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  let tell: ((viewer: { language: string; name: string | null; buttons?: unknown }) => void) | null = null;
  (window as { hideRemote?: unknown }).hideRemote = { bridge: 1, onViewer: (listener: typeof tell) => { tell = listener; } };
  const { createActions: actionsOf } = await import("./actions");
  const { TooltipProvider: Tips } = await import("./components/ui/tooltip");
  const { useShellStore: shellStore } = await import("./store");
  const { TitleRow: Row } = await import("./TitleRow");
  const start = () => (document.querySelector("[data-title-row] > div") as HTMLElement | null)?.style.paddingLeft ?? null;
  try {
    await act(async () => shellStore.setState({ rest: { navigator: { devices: [own], peers: [], focused_device_id: "local" } } } as never));
    const root = createRoot(document.body.appendChild(document.createElement("div")));
    await act(async () => root.render(<Tips><Row actions={actionsOf(() => true)} /></Tips>));
    // Before the window has said anything, the row starts as it did.
    expect(start()).toBe("var(--spacing-sm)");
    // The view starts 48 points in (after the rail); the buttons cover its first 21.
    const covered = 21;
    await act(async () => tell!({ language: "en", name: "build-box", buttons: covered }));
    expect(start()).toBe(`calc(${covered}px + var(--spacing-xs))`);
    // Full screen, or a rail wide enough to clear them: nothing covered.
    await act(async () => tell!({ language: "en", name: "build-box", buttons: 0 }));
    expect(start()).toBe("var(--spacing-sm)");
    // A desktop app of an earlier build says no width at all.
    await act(async () => tell!({ language: "en", name: "build-box", buttons: covered }));
    await act(async () => tell!({ language: "en", name: "build-box" }));
    expect(start()).toBe("var(--spacing-sm)");
    await act(async () => root.unmount());
  } finally {
    delete (window as { hideRemote?: unknown }).hideRemote;
    vi.unstubAllGlobals();
    vi.resetModules();
  }
});
