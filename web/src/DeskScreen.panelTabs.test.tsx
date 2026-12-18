// @vitest-environment jsdom
// The bot room's panel tabs pressed while a thread's left stands (mission-168 scenario S13, fix-1): the tab pressed
// comes in front and the thread's left folds with its thread, and the keyboard going back to what opened the left
// selects no tab. Kept apart from `DeskScreen.test.tsx`, whose harness this borrows the least of.
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createActions } from "./actions";
import { TooltipProvider } from "./components/ui/tooltip";
import type { DeskSection, DeskThreadPage, DeskThreadRow, DeskThreadsSection, SnapshotRest } from "./snapshot";
import { DeskScreen } from "./DeskScreen";
import { openThread, showDesk } from "./deskRoom";
import { clientI18n } from "./i18n/translator";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";
import { emptyScope } from "../test/legacyAgentScope";
import { layOutConversation } from "./components/desk/thread-test-layout";

// Thread 1's page, answered as the core answers a `read`; the conversation's own page is not what this reads.
vi.mock("./deskThreadCall", async (load) => ({
  ...(await load<typeof import("./deskThreadCall")>()),
  callDeskThreads: (call: { read?: { thread?: number } }) => Promise.resolve(call.read?.thread === 1 ? { ok: true, value: PAGE } : { ok: false, code: "thread_not_found" }),
}));

const ROW = {
  number: 1, opener: { kind: "operator" }, at_unix_ms: 0, last_at_unix_ms: 0, agent: "claude", title: "first post", text: "first post", text_cut: false, files: 0, attachments: [],
  preview: null, summary: null, replies: 0, sessions: 0, state: "done", wait: null, unread: false, mark: "quiet", mark_read: false, blocked: null, rev: 1,
} as unknown as DeskThreadRow;
const PAGE = {
  row: ROW, agent: "claude", model: null, effort: null, head: { item: 1, text: "first post", mentions: [], attachments: [], at_unix_ms: 0 }, items: [], more: false,
  queued: [], queued_max: 8, queued_paused: false, queued_held: false, queued_cleared: null, spawned: [], cards: [], records: [], gone_threads: [],
} as unknown as DeskThreadPage;
const THREADS = { rows: [ROW], more: false, live_rows: [], live_more: 0, sweep_rev: 0, counts: { asking: 0, reads: 0, active: 0 }, asking: [], active: [], unread: false, asks: [], unreadable: false } as unknown as DeskThreadsSection;
const DESK = {
  selection: { agent: "claude", model: null, effort: null },
  agents: [{ id: "claude", label: "Claude Code", state: "ready", detail: null, signed_in: true, login_command: "claude /login", models: [], efforts: [] }],
  settings: { enabled: true, location: "worktree", threads_cap: null },
  lane: { view_width: null, session_width: null },
} as unknown as DeskSection;
const REST = {
  navigator: { focused_device_id: "local", focused_checkout_id: null, focused_workspace_id: null, devices: [{ id: "local", label: "This Mac", kind: "local", state: "local" }],
    workspaces: [{ id: "w-repo", label: "repo", path: "/work/repo", device_id: "local", agent_scope: emptyScope(), checkouts: [{ id: "c-home", workspace_id: "w-repo", path: "/work/repo", label: "main", is_primary: true, tabs: [], active_tab_id: null, strip: [] }] }] },
} as unknown as SnapshotRest;
/** Thread 1's desk in front with one mission tab, so its left has something to show. */
const DESK_VIEW = {
  device_id: "local", path: "hide:desk/thread/1", thread: 1, opened: 0, in_front_since: 0,
  layout: { root: { area: { id: "a1", active: "d1", displays: [{ id: "d1", tab_id: null, path: "", label: "데모 정리", kind: "card", committed: null, preview: false, state: "open", reason: null, card: { kind: "mission", mission: "mission-1" } }] } }, active_area: "a1", display_count: 1, limits: { areas: 6, depth: 3, displays: 32 } },
};

describe("the bot room's panel tabs over a thread's left", () => {
  let container: HTMLDivElement;
  let root: Root;
  let saved: ReturnType<typeof useShellStore.getState>;
  let savedUi: ReturnType<typeof useUiStore.getState>;

  beforeEach(async () => {
    saved = useShellStore.getState();
    savedUi = useUiStore.getState();
    vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
    vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
    Element.prototype.scrollIntoView = () => {};
    layOutConversation();
    container = document.createElement("div");
    document.body.append(container);
    root = createRoot(container);
    await act(async () => { await clientI18n.changeLanguage("en"); });
  });
  afterEach(async () => {
    await act(async () => root.unmount());
    container.remove();
    useShellStore.setState(saved, true);
    useUiStore.setState(savedUi, true);
    vi.unstubAllGlobals();
  });

  const tabTrigger = (tab: string) => document.body.querySelector<HTMLElement>(`[data-room-panel-tab='${tab}']`)!;
  /** A tab pressed with the pointer as a browser presses it: the press on `mousedown`, then the keyboard on the tab. */
  const pressTab = async (tab: string) => {
    const trigger = tabTrigger(tab);
    await act(async () => {
      trigger.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0 }));
      trigger.focus();
    });
  };
  const standing = () => ({ tab: useUiStore.getState().deskRoom.tab, left: document.body.querySelector("[data-desk-thread-left]") !== null });

  it("brings the tab pressed in front and folds the thread's left, the keyboard handed back selecting nothing", async () => {
    const actions = createActions(() => true);
    await act(async () => {
      useUiStore.getState().setScreen({ kind: "desk" });
      useShellStore.setState({ connection: "live", rest: { ...REST, desk_view: DESK_VIEW } as never, desk: DESK, deskThreads: THREADS, deskLive: null, deskJobs: { jobs: [], workers: [], named: [], records: [], moved: [], glance: { sessions: [], files: [] } }, deskMentions: { sessions: [], projects: [], threads: [] } });
      useUiStore.getState().setDeskRoom((now) => showDesk(openThread(now, 1)));
      root.render(<TooltipProvider><DeskScreen actions={actions} /></TooltipProvider>);
    });
    await act(async () => { await new Promise((resolve) => setTimeout(resolve, 0)); });
    expect(standing()).toEqual({ tab: "threads", left: true });

    // 개요 pressed over the left: 개요 in front, the left folded with its thread.
    await pressTab("overview");
    expect(standing()).toEqual({ tab: "overview", left: false });
    // 스레드 pressed: the thread stands again with its left (frame 20), the 스레드 tab having the keyboard.
    await pressTab("threads");
    expect(standing()).toEqual({ tab: "threads", left: true });
    // 개요, 파일 and 자동화 pressed over that left each stay in front (S13).
    for (const tab of ["overview", "files", "automations"]) {
      await pressTab(tab);
      expect(standing(), tab).toMatchObject({ tab, left: false });
      await pressTab("threads");
      expect(standing()).toEqual({ tab: "threads", left: true });
    }
  });
});
