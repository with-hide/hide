// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { emptyScope } from "../test/legacyAgentScope";
import { legacyAgentRow } from "../test/legacyAgentRow";
import { createActions } from "./actions";
import { TooltipProvider } from "./components/ui/tooltip";
import { DESK_ROOM_CLOSED, leftSession } from "./deskRoom";
import { configureDeskThreadCalls } from "./deskThreadCall";
import { resetRecent } from "./recent";
import { clientI18n } from "./i18n/translator";
import { Palette } from "./Palette";
import type { DeskSection, DeskThreadRow, SnapshotRest } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";
import type { DispatchFn } from "./ws";

Element.prototype.scrollIntoView = () => {};

const rest = {
  navigator: {
    focused_device_id: "local", focused_checkout_id: "c1", focused_workspace_id: "w1",
    devices: [{ id: "local", kind: "local", agent_scope: { ...emptyScope(), desk_asks: [3] } }],
    agents: [legacyAgentRow({ id: "a1", pane_id: "p1", identity_label: "Login fix", agent_kind: "claude", mark: "going", group: "working", status_code: "working", changed_at_unix_ms: null, emphasized: false, unread: false })],
    workspaces: [{
      agent_scope: emptyScope(), id: "w1", label: "fixture", path: "/tmp/fixture", device_id: "local", registered: true, temporary: false, pinned: false, inactive_checkouts: { expanded: false, checkout_ids: [] },
      pull_requests: [{ number: 12345, title: "Login retry", url: "https://github.com/o/r/pull/12345", badge: "open", review: null, is_draft: false, state: "mergeable", head_branch: "fix" }],
      checkouts: [{ agent_scope: emptyScope(), id: "c1", workspace_id: "w1", label: "main", path: "/tmp/fixture", branch: "main", purpose: null, is_worktree: false, exists: true, has_panes: true, pull_request: null, active_tab_id: "t1", strip: [], tabs: [{ id: "t1", workspace_id: "w1", checkout_id: "c1", label: "Tab 1", empty: false, delegated: false, panes: [{ id: "p1", device_id: "local", device_pane_id: "p1", cwd: "/tmp/fixture", engine_label: null, terminal_title: null, identity_label: null, status_code: "working", requires_close_confirmation: false, requires_close_status_check: false }] }] }],
    }],
  },
  missions: { items: [{ id: "mission-a", title: "Login mission", project: "fixture", device_id: "local", nodes: [{ status: "done" }, { status: "running" }] }] },
  ui_state: {},
} as unknown as SnapshotRest;

const desk = {
  settings: { enabled: true },
  selection: { agent: null },
  bots: [{ id: "b-deploy", name: "Deploy" }, { id: "hide", name: "Hide", default: true }],
  lane: {},
} as unknown as DeskSection;

const thread: DeskThreadRow = {
  number: 3, bot: "b-deploy", opener: { kind: "operator" }, at_unix_ms: 5, last_at_unix_ms: 25,
  agent: null, title: "Sign the build", text: "Sign the build\nCheck the signing key.", text_cut: false, files: 0,
  attachments: [], preview: { kind: "text", text: "The signature is ready." }, summary: null, replies: 2, sessions: 1,
  state: "working", wait: null, unread: true, mark: "going", mark_read: false, blocked: null, rev: 2, projects: [], running: 0, waiting_since_unix_ms: null, moved_at_unix_ms: 25,
};

describe("⌘K on Desk", () => {
  let container: HTMLDivElement;
  let root: Root;
  let saved: ReturnType<typeof useShellStore.getState>;
  let savedUi: ReturnType<typeof useUiStore.getState>;
  let sent: Parameters<DispatchFn>[0][];
  let previousCalls: DispatchFn | null;
  const send: DispatchFn = (event) => { sent.push(event); return true; };
  const threadCalls = () => sent.filter((event) => event.kind === "desk_thread_call");
  /** The cards Desk's desk was asked to open, in order. */
  const cards = () => sent.filter((event) => event.kind === "desk_view_open").map((event) => (event.payload as { card: unknown }).card);

  beforeEach(async () => {
    saved = useShellStore.getState();
    savedUi = useUiStore.getState();
    vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
    vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
    sent = [];
    previousCalls = configureDeskThreadCalls(send);
    container = document.createElement("div");
    document.body.append(container);
    root = createRoot(container);
    await act(async () => { await clientI18n.changeLanguage("en"); });
    useShellStore.setState({ rest, desk, deskThreads: null, agents: [] });
    useUiStore.setState({ screen: { kind: "desk" }, deskRoom: DESK_ROOM_CLOSED, overlay: "search" });
  });
  afterEach(async () => {
    await act(async () => root.unmount());
    container.remove();
    useShellStore.setState(saved, true);
    useUiStore.setState(savedUi, true);
    configureDeskThreadCalls(previousCalls);
    resetRecent();
    vi.unstubAllGlobals();
  });

  const open = async (query: string) => {
    const actions = createActions(send);
    await act(async () => root.render(<TooltipProvider><Palette actions={actions} /></TooltipProvider>));
    const input = document.querySelector<HTMLInputElement>("[data-palette-input]")!;
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, query);
      input.dispatchEvent(new Event("input", { bubbles: true }));
    });
  };
  const press = async (init: KeyboardEventInit) => act(async () => {
    document.querySelector("[data-palette-input]")!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true, ...init }));
  });
  const groups = () => [...document.querySelectorAll("[data-palette-group]")].map((group) => group.getAttribute("data-palette-group"));

  const system = (platform: "MacIntel" | "Win32" | "Linux x86_64") => Object.defineProperty(navigator, "platform", { value: platform, configurable: true });
  /** Moves the highlight with the arrow keys onto the row of `group`, the row Enter then acts on. */
  const highlight = async (group: string) => {
    for (let step = 0; step < 12; step += 1) {
      if (document.querySelector(`[data-palette-group="${group}"] [data-selected="true"]`)) return;
      await act(async () => document.querySelector("[data-palette-input]")!.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true })));
    }
    throw new Error(`no row of ${group} could be highlighted`);
  };

  it("opens with the threads last asked, bot chips and commands in one list, and goes on with a thread", async () => {
    useShellStore.setState({ deskThreads: { rows: [{ ...thread, operator_at_unix_ms: Date.now() - 120_000 }], live_rows: [], asks: [] } as never });
    await open("");
    expect(groups()).toEqual(["recent", "bots", "commands"]);
    const line = document.querySelector('[data-palette-group="recent"] [data-palette-row="thread:3"]')!;
    expect(line.textContent).toContain("Working");
    expect(line.textContent).toContain("2m");
    await highlight("recent");
    await press({});
    expect(useUiStore.getState().deskRoom).toMatchObject({ thread: 3, bot: "b-deploy" });
    // In front now, it is no longer something to go on with.
    await act(async () => useUiStore.setState({ overlay: "search" }));
    expect(groups()).toEqual(["bots", "commands"]);
    await act(async () => useUiStore.setState({ deskRoom: DESK_ROOM_CLOSED }));
    await highlight("bots");
    await press({});
    expect(useUiStore.getState().deskRoom.bot).toBe("b-deploy");
    expect(useUiStore.getState().deskRoom.thread).toBeNull();
  });

  it("gives bot chips the same accessible names as their tile status", async () => {
    useShellStore.setState({
      desk: { ...desk, bots: [...desk.bots!, { ...desk.bots![0]!, id: "b-release", name: "Release" }] },
      deskThreads: {
        rows: [thread], live_rows: [{ ...thread, number: 4, bot: "b-release" }], asks: [],
        bots: [{ bot: "b-deploy", turn: true, unread: true }, { bot: "hide", turn: false, unread: true }],
      } as never,
    });
    await open("");
    const bots = document.querySelector('[data-palette-group="bots"]')!;
    expect(bots.querySelector('[role="option"][aria-label="Deploy · your turn"]')).not.toBeNull();
    expect(bots.querySelector('[role="option"][aria-label="Hide · new reply"]')).not.toBeNull();
    const working = bots.querySelector('[role="option"][aria-label="Release · working"]');
    expect(working?.querySelector('[data-bot-face-with-dot="reply"] [data-mark="going"]')).not.toBeNull();
    await open("Sign the build");
    expect(document.querySelector('[role="option"][data-palette-row="thread:3"]')?.getAttribute("aria-description")).toBe("Deploy · your turn");
  });

  // Letter 55650, review round 1 (C6): a bot's ask leads ⌘K as the sidebar's 내 차례 line does, and ↵ opens its
  // thread with the keyboard in its reply box.
  it("leads with a bot's ask, which opens its thread with the keyboard in its reply box", async () => {
    useShellStore.setState({
      deskThreads: { rows: [thread], live_rows: [], asks: [{ id: "desk:3:9", thread: 3, bot: "b-deploy", title: "Sign the build", since_unix_ms: 0, ask: { kind: "question", line: "Make a new key?" } }] } as never,
    });
    await open("");
    expect(groups()[0]).toBe("needs-you");
    expect(document.querySelector('[data-palette-group="needs-you"]')?.textContent).toContain("Deploy · Make a new key?");
    await highlight("needs-you");
    await press({});
    expect(useUiStore.getState().deskRoom.thread).toBe(3);
    expect(useUiStore.getState().deskRoom.keyboard, "the keyboard goes to its reply box").toBe("side");
  });

  it.each([
    { query: "Make a new key", rows: [thread] },
    { query: "Sign the build", rows: [thread] },
    { query: "Make a new key", rows: [] },
  ])("finds the asking thread once and focuses its reply for $query", async ({ query, rows }) => {
    useShellStore.setState({ deskThreads: {
      rows, live_rows: [],
      asks: [{ id: "desk:3:9", thread: 3, bot: "b-deploy", title: "Sign the build", since_unix_ms: 0, ask: { kind: "question", line: "Make a new key?" } }],
    } as never });
    await open(query);
    expect(groups()).toEqual(["threads"]);
    expect(document.querySelectorAll('[data-palette-row="thread:3"]')).toHaveLength(1);
    await press({});
    expect(useUiStore.getState().deskRoom).toMatchObject({ thread: 3, bot: "b-deploy", keyboard: "side" });
    expect(threadCalls()).toHaveLength(0);
  });

  it("opens a matching session at the left of Desk on Enter", async () => {
    await open("login");
    expect(groups()).toEqual(expect.arrayContaining(["agents", "pull-requests", "missions"]));
    await highlight("agents");
    await press({});
    expect(leftSession(useUiStore.getState().deskRoom)).toBe("p1");
    expect(useUiStore.getState().screen).toEqual({ kind: "desk" });
    expect(threadCalls()).toHaveLength(0);
  });

  it("opens a matching thread with Enter without posting", async () => {
    useShellStore.setState({ deskThreads: { rows: [thread], live_rows: [], asks: [] } as never });
    await open("signing key");
    expect(groups()).toEqual(["threads"]);
    await press({});
    expect(useUiStore.getState().deskRoom).toMatchObject({ thread: 3, bot: "b-deploy", keyboard: "side" });
    expect(threadCalls()).toHaveLength(0);
  });

  it("finds a bot by name and opens its room with Enter", async () => {
    await open("Deploy");
    expect(groups()).toEqual(["bots"]);
    await press({});
    expect(useUiStore.getState().deskRoom).toMatchObject({ bot: "b-deploy", thread: null, left: null });
    expect(threadCalls()).toHaveLength(0);
  });

  it.each([["MacIntel", { metaKey: true }], ["Win32", { ctrlKey: true }], ["Linux x86_64", { ctrlKey: true }]] as const)(
    "opens the selected session in its tab with the platform shortcut on %s", async (platform, held) => {
      system(platform);
      await open("login");
      await highlight("agents");
      const focused = () => sent.filter((event) => event.kind === "focus_pane").map((event) => (event.payload as { pane_id: string }).pane_id);
      await press({ ...held, isComposing: true });
      expect(focused()).toEqual([]);
      await press(held);
      expect(focused()).toEqual(["p1"]);
      expect(leftSession(useUiStore.getState().deskRoom)).toBeNull();
      expect(threadCalls()).toHaveLength(0);
    },
  );

  it("opens a PR and a mission as cards on Desk's desk without opening a session", async () => {
    system("MacIntel");
    await open("login mission");
    const mission = document.querySelector<HTMLElement>('[data-palette-row="mission:mission-a"]')!;
    expect(mission.textContent).toContain("1/2 · fixture");
    await act(async () => mission.click());
    let room = useUiStore.getState().deskRoom;
    expect(leftSession(room)).toBeNull();
    expect(cards().at(-1)).toEqual({ kind: "mission", mission: "mission-a" });

    await act(async () => useUiStore.setState({ overlay: "search", deskRoom: DESK_ROOM_CLOSED }));
    await open("12345");
    await press({});
    room = useUiStore.getState().deskRoom;
    expect(leftSession(room)).toBeNull();
    expect(cards().at(-1)).toMatchObject({ kind: "pull_request", number: 12345 });
  });

  it("keeps an unmatched query open without a posting row or shortcut over Workspace", async () => {
    system("MacIntel");
    useUiStore.setState({ screen: { kind: "workspace" } });
    await open("an unrelated query");
    expect(groups()).toEqual([]);
    await press({ metaKey: true });
    expect(useUiStore.getState().overlay).toBe("search");
    expect(threadCalls()).toHaveLength(0);
  });

  it("finds a mission and an automation on any other screen too, and opens the automation on its screen", async () => {
    useUiStore.setState({ screen: { kind: "workspace" } });
    useShellStore.setState({ automations: { unseen: 0, items: [{ id: "nightly", name: "Login digest", task: "Sum up the logins", schedule: { kind: "daily", time: "09:00" }, reads_as: { kind: "daily", time: "09:00" }, next_run_at_unix_ms: 1, agent: { kind: "claude" }, running: false, done: false, unseen: 0, records: [] }] } as never });
    await open("login");
    expect(groups()).toEqual(expect.arrayContaining(["missions", "automations"]));
    expect(document.querySelector('[data-palette-row="mission:mission-a"] [data-kind-icon="mission"]')).not.toBeNull();
    await act(async () => document.querySelector<HTMLElement>('[data-palette-row="automation:nightly"]')!.click());
    expect(useUiStore.getState().screen).toEqual({ kind: "automations" });
    expect(useUiStore.getState().automations.selected).toBe("nightly");
  });

  it("never folds the agents a pull request's number names, however many", async () => {
    useUiStore.setState({ screen: { kind: "workspace" } });
    const linked = Array.from({ length: 6 }, (_, index) => legacyAgentRow({ id: `a${index}`, pane_id: `p${index}`, identity_label: `Retry step ${index}`, agent_kind: "claude", mark: "going", group: "working", status_code: "working", changed_at_unix_ms: null, emphasized: false, unread: false, request: { pull_requests: [{ number: 12345, title: "Login retry", url: "https://github.com/o/r/pull/12345", head_branch: "fix" }] } as never }));
    useShellStore.setState({ rest: { ...rest, navigator: { ...rest.navigator!, agents: linked } } as SnapshotRest });
    await open("12345");
    const agentRows = [...document.querySelectorAll('[data-palette-group="agents"] [data-palette-row]')].map((row) => row.getAttribute("data-palette-row"));
    expect(agentRows).toEqual(["agent:p0", "agent:p1", "agent:p2", "agent:p3", "agent:p4", "agent:p5"]);
  });

  it("folds a kind past four results under one row that Enter unfolds and folds again", async () => {
    const many = Array.from({ length: 6 }, (_, index) => legacyAgentRow({ id: `a${index}`, pane_id: `p${index}`, identity_label: `Login step ${index}`, agent_kind: "claude", mark: "going", group: "working", status_code: "working", changed_at_unix_ms: null, emphasized: false, unread: false }));
    useShellStore.setState({ rest: { ...rest, navigator: { ...rest.navigator!, agents: many } } as SnapshotRest });
    await open("login step");
    const agentRows = () => [...document.querySelectorAll('[data-palette-group="agents"] [data-palette-row]')].map((row) => row.getAttribute("data-palette-row"));
    expect(agentRows()).toEqual(["agent:p0", "agent:p1", "agent:p2", "agent:p3", "more:agents"]);
    expect(document.querySelector('[data-palette-row="more:agents"]')!.textContent).toContain("Show 2 more");
    for (let step = 0; step < 4; step += 1) await act(async () => document.querySelector("[data-palette-input]")!.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true })));
    await press({});
    expect(agentRows()).toEqual(["agent:p0", "agent:p1", "agent:p2", "agent:p3", "more:agents", "agent:p4", "agent:p5"]);
    expect(useUiStore.getState().overlay).toBe("search");
    await press({});
    expect(agentRows()).toHaveLength(5);
  });
});
