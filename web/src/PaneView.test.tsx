// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import { TooltipProvider } from "./components/ui/tooltip";
import { initializeInterfaceI18n } from "./i18n/instance";
import { PaneView } from "./PaneView";
import type { PaneHeader, PaneRow, SnapshotRest } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";
import { blankPane } from "./blankRows";

// The conversation's own content is the session thread's; this file checks only where it stands against the turn row.
vi.mock("./PaneConversation", () => ({ PaneConversation: ({ paneId }: { paneId: string }) => <div data-conversation-body={paneId} /> }));
// No terminal is drawn in jsdom; the row lies over its host whether or not one is.
vi.mock("./terminals", async (original) => ({ ...await original<typeof import("./terminals")>(), attachTerminal: () => () => {}, setTextScale: () => {}, requestView: () => {} }));

vi.hoisted(() => { HTMLCanvasElement.prototype.getContext = () => null; });
// What the session made is drawn by its own parts, each tested beside it; the order test stands each in as a marker.
const made = vi.hoisted(() => ({ on: false }));
vi.mock("./ViewComments", async (original) => {
  const real = await original<typeof import("./ViewComments")>();
  return {
    ...real,
    usePaneViewRows: (paneId: string) => { const rows = real.usePaneViewRows(paneId); return made.on ? [{} as never] : rows; },
    PaneViews: (props: Parameters<typeof real.PaneViews>[0]) => (made.on ? <span data-made="views" /> : <real.PaneViews {...props} />),
  };
});
vi.mock("./PaneMissionChip", async (original) => {
  const real = await original<typeof import("./PaneMissionChip")>();
  return { ...real, PaneWorkChip: (props: Parameters<typeof real.PaneWorkChip>[0]) => (made.on ? <span data-made="work" /> : <real.PaneWorkChip {...props} />) };
});
vi.mock("./PaneHeaderBand", async (original) => {
  const real = await original<typeof import("./PaneHeaderBand")>();
  return { ...real, PanePrChip: (props: Parameters<typeof real.PanePrChip>[0]) => (made.on ? <span data-made="pr" /> : <real.PanePrChip {...props} />) };
});
const savedShell = useShellStore.getState();
const savedUi = useUiStore.getState();
afterEach(() => {
  useShellStore.setState(savedShell, true);
  useUiStore.setState(savedUi, true);
  vi.unstubAllGlobals();
  document.body.innerHTML = "";
});

const PANE: PaneRow = { ...blankPane(),
  device_id: "local", device_pane_id: "p1", id: "p1", engine_label: null, terminal_title: "claude", cwd: "/work/app",
  status_code: "waiting", requires_close_confirmation: false, requires_close_status_check: false, identity_label: "실습 폴더 구성",
};
const HEADER: PaneHeader = {
  working: false, notice: null, band: null,
  request: { text: "실습 폴더 구성 맡겨줘", images: 0 },
  waiting_on_children: 1, waiting_on_background: 1, progress: null,
};

async function mount(mode: "one_line" | "two_lines" | "off") {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  initializeInterfaceI18n("en");
  useShellStore.setState({ agents: [], rest: { status: { pane_focus_request: null }, ui_state: { pane_turn_row_mode: mode }, terminal: { headers: { p1: HEADER } } } as unknown as SnapshotRest });
  useUiStore.setState({ screen: { kind: "workspace" } as never, overviewOpen: false, paneConversation: null });
  const actions = createActions(() => true);
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  await act(async () => root.render(<TooltipProvider><PaneView pane={PANE} transport={undefined} focused={false} scale={1} actions={actions} agentKind="claude" markSymbol="waiting" markTone="" paneCount={1} zoomed={false} /></TooltipProvider>));
  const conversation = async (on: boolean) => {
    await act(async () => useUiStore.setState({ paneConversation: on ? { paneId: "p1", session: "s1" } : null }));
  };
  return { container, conversation, unmount: async () => { await act(async () => root.unmount()); } };
}

const rows = (container: HTMLElement) => [...container.querySelectorAll<HTMLElement>("[data-pane-header-band]")];

it("keeps the terminal's turn row over the conversation, with the same words, and starts the conversation under it", async () => {
  const { container, conversation, unmount } = await mount("one_line");
  try {
    const [terminal] = rows(container);
    expect(terminal?.closest("[data-pane-turn-row-place]")?.getAttribute("data-pane-turn-row-place")).toBe("overlay");
    const words = terminal!.textContent;
    expect(words).toBe("실습 폴더 구성 맡겨줘→Waiting on 1 child·Waiting on 1 background task");
    expect(terminal!.querySelector("[data-pane-background-wait]")?.textContent).toBe("Waiting on 1 background task");

    await conversation(true);
    // One row, the same one, now taking its height above the conversation rather than lying over it.
    expect(rows(container)).toHaveLength(1);
    const [row] = rows(container);
    expect(row!.textContent).toBe(words);
    const place = row!.closest("[data-pane-turn-row-place]")!;
    expect(place.getAttribute("data-pane-turn-row-place")).toBe("flow");
    const body = container.querySelector("[data-pane-conversation='p1']")!;
    expect(body.querySelector("[data-conversation-body='p1']")).not.toBeNull();
    expect(place.nextElementSibling).toBe(body);
    // The request still opens the turn card, and the children button keeps its list.
    expect(row!.querySelector("[data-pane-turn-request='p1']")).not.toBeNull();

    await conversation(false);
    expect(rows(container)[0]?.closest("[data-pane-turn-row-place]")?.getAttribute("data-pane-turn-row-place")).toBe("overlay");
  } finally { await unmount(); }
});

it("draws no turn row in either mode while the View menu turns it off", async () => {
  const { container, conversation, unmount } = await mount("off");
  try {
    expect(rows(container)).toHaveLength(0);
    await conversation(true);
    expect(rows(container)).toHaveLength(0);
    expect(container.querySelector("[data-pane-conversation='p1'] [data-conversation-body='p1']")).not.toBeNull();
  } finally { await unmount(); }
});

it("stacks the turn row in two lines over the conversation as over the terminal", async () => {
  const { container, conversation, unmount } = await mount("two_lines");
  try {
    expect(rows(container)[0]?.getAttribute("data-pane-turn-row-mode")).toBe("two_lines");
    await conversation(true);
    expect(rows(container)[0]?.getAttribute("data-pane-turn-row-mode")).toBe("two_lines");
  } finally { await unmount(); }
});

// Operator decision 2026-12-04 (Doop page `봇 스레드 위쪽 정리 (12-04)`, frame ⑦): the pane head reads what its session
// made in the order a Hide Bot thread's rows draw it.
it("draws what the session made in one order: its views, then its work chip, then its PR mark", async () => {
  made.on = true;
  const { container, unmount } = await mount("off");
  try {
    expect([...container.querySelectorAll<HTMLElement>("[data-made]")].map((part) => part.dataset.made)).toEqual(["views", "work", "pr"]);
  } finally {
    made.on = false;
    await unmount();
  }
});

it("offers Retry beside Close pane on a failed restored pane and dispatches one reconnect_pane event", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  initializeInterfaceI18n("en");
  useShellStore.setState({
    agents: [],
    rest: { status: { pane_focus_request: null }, ui_state: { pane_turn_row_mode: "off" }, terminal: { headers: {} } } as unknown as SnapshotRest,
  });
  useUiStore.setState({ screen: { kind: "workspace" } as never, overviewOpen: false, paneConversation: null });
  const events: unknown[] = [];
  const actions = createActions((event) => {
    events.push(event);
    return true;
  });
  const failedPane: PaneRow = { ...PANE, id: "h1:p3", device_pane_id: "h1:p3", failed_terminal_id: "terminal-h1-p3" };
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  try {
    await act(async () =>
      root.render(
        <TooltipProvider>
          <PaneView pane={failedPane} transport={undefined} focused={false} scale={1} actions={actions} agentKind="claude" markSymbol="waiting" markTone="" paneCount={1} zoomed={false} />
        </TooltipProvider>,
      ),
    );
    const retry = container.querySelector<HTMLButtonElement>("[data-pane-restore-retry='h1:p3']");
    expect(retry).not.toBeNull();
    expect(retry?.textContent).toBe("Retry");
    expect(retry?.disabled).toBe(false);
    await act(async () => {
      retry?.click();
    });
    expect(events).toEqual([{ schema_version: 2, kind: "reconnect_pane", payload: { pane_id: "h1:p3" } }]);

    // In-flight retry disables the button and shows Retrying… with aria-busy.
    await act(async () =>
      root.render(
        <TooltipProvider>
          <PaneView pane={failedPane} transport={{ pane_id: "h1:p3", closed: false, exit_code: null, transport_state: "idle", transport_message: null, retrying: true, transport_generation: 0, transport_attempt: 0, transport_last_attempt_at_unix_ms: null, transport_exit_category: null, transport_retry_decision: "" }} focused={false} scale={1} actions={actions} agentKind="claude" markSymbol="waiting" markTone="" paneCount={1} zoomed={false} />
        </TooltipProvider>,
      ),
    );
    const retrying = container.querySelector<HTMLButtonElement>("[data-pane-restore-retry='h1:p3']");
    expect(retrying?.disabled).toBe(true);
    expect(retrying?.getAttribute("aria-busy")).toBe("true");
    expect(retrying?.textContent).toBe("Retrying…");

    // Failed retry shows the pane-local reason on the pane body and re-enables Retry.
    await act(async () =>
      root.render(
        <TooltipProvider>
          <PaneView pane={failedPane} transport={{ pane_id: "h1:p3", closed: false, exit_code: null, transport_state: "idle", transport_message: null, retrying: false, retry_error: "folder missing", transport_generation: 0, transport_attempt: 0, transport_last_attempt_at_unix_ms: null, transport_exit_category: null, transport_retry_decision: "" }} focused={false} scale={1} actions={actions} agentKind="claude" markSymbol="waiting" markTone="" paneCount={1} zoomed={false} />
        </TooltipProvider>,
      ),
    );
    const failedAgain = container.querySelector<HTMLButtonElement>("[data-pane-restore-retry='h1:p3']");
    expect(failedAgain?.disabled).toBe(false);
    expect(container.querySelector("[data-pane-restore-error='true']")?.textContent).toBe("folder missing");

    // Offline connected device disables Retry so it cannot be pressed while disconnected.
    const remotePane: PaneRow = { ...failedPane, id: "remote:mini:pane:h1:p3", device_id: "mini", device_pane_id: "h1:p3" };
    await act(async () =>
      root.render(
        <TooltipProvider>
          <PaneView pane={remotePane} transport={undefined} focused={false} scale={1} actions={actions} agentKind="claude" markSymbol="waiting" markTone="" paneCount={1} zoomed={false} local={false} offline />
        </TooltipProvider>,
      ),
    );
    const offlineRetry = container.querySelector<HTMLButtonElement>("[data-pane-restore-retry='remote:mini:pane:h1:p3']");
    expect(offlineRetry?.disabled).toBe(true);
  } finally {
    await act(async () => root.unmount());
  }
});

it("says a kept conversation goes on with Retry, and every other failure as before", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  initializeInterfaceI18n("en");
  useShellStore.setState({
    agents: [],
    rest: { status: { pane_focus_request: null }, ui_state: { pane_turn_row_mode: "off" }, terminal: { headers: {} } } as unknown as SnapshotRest,
  });
  useUiStore.setState({ screen: { kind: "workspace" } as never, overviewOpen: false, paneConversation: null });
  const container = document.createElement("div");
  const root = createRoot(container);
  const card = async (kept: boolean) => {
    const pane: PaneRow = { ...PANE, id: "h1:p3", device_pane_id: "h1:p3", failed_terminal_id: "terminal-h1-p3", ...(kept ? { conversation_kept: true } : {}) };
    await act(async () => root.render(<TooltipProvider><PaneView pane={pane} transport={undefined} focused={false} scale={1} actions={createActions(() => true)} agentKind="claude" markSymbol="waiting" markTone="" paneCount={1} zoomed={false} /></TooltipProvider>));
    return container.querySelector("[data-pane-restore-failed]")?.textContent;
  };
  try {
    expect(await card(true)).toContain("Its conversation is kept; retry to continue it.");
    const other = await card(false);
    expect(other).toContain("Check its folder, then retry or close this pane.");
    expect(other).not.toContain("conversation");
  } finally {
    await act(async () => root.unmount());
  }
});
