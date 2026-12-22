// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { createActions } from "./actions";
import { deskOpenSend, type DeskOpen } from "./deskDesk";
import { configureDeskThreadCalls } from "./deskThreadCall";
import { DESK_ROOM_CLOSED, deskShown } from "./deskRoom";
import type { Checkout, DeskOutput, SnapshotRest } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";
import { workspaceKey } from "./viewLayout";
import type { DispatchFn } from "./ws";

// Expected answers are PRD desk-own-desk D-03, D-12, D-15, B10, B11, B14,
// B16, B17, B34, B37-B39 and PRD desk-2-ui B7, B26: what a press in Desk
// opens is one `desk_view_open`, which the core puts in front of Desk's own
// desk, and the desk shows, beside the session open beside Desk or at the
// window's right edge, with no checkout brought in front.

const checkout = (id: string, path: string, pane: string): Checkout => ({
  id, workspace_id: `w-${id}`, path, label: id, branch: null, purpose: null, is_worktree: false, exists: true, has_panes: true, pull_request: null, agent_scope: undefined as never, next_tab_label: "Tab 2",
  tabs: [{ id: `t-${id}`, workspace_id: `w-${id}`, checkout_id: id, label: "Tab 1", empty: false, delegated: false, panes: [{ id: pane, device_id: "local", device_pane_id: pane, cwd: path, engine_label: null, terminal_title: null, identity_label: null, status_code: "idle", requires_close_confirmation: false, requires_close_status_check: false }] }], active_tab_id: `t-${id}`, strip: [],
});
const workspace = (one: Checkout, pulls: { number: number; url: string }[] = []) => ({ id: one.workspace_id, label: one.label, device_id: "local", path: one.path, registered: true, temporary: false, pinned: false, inactive_checkouts: { expanded: false, checkout_ids: [] }, agent_scope: undefined as never, checkouts: [one], pull_requests: pulls });
const layout = { root: { area: { id: "a1", active: "d1", displays: [{ id: "d1" }] } }, active_area: "a1", display_count: 1, limits: { areas: 6, depth: 3, displays: 32 } };
const rest = {
  navigator: { focused_device_id: "local", focused_checkout_id: "front", focused_workspace_id: "w-front", devices: [{ id: "local", kind: "local" }], workspaces: [workspace(checkout("front", "/front", "p-front")), workspace(checkout("repo", "/repo", "p-session"), [{ number: 2911, url: "https://github.com/o/r/pull/2911" }])] },
  ui_state: {},
  desk_view: { device_id: "local", path: "hide:desk", layout, opened: 0 },
} as unknown as SnapshotRest;
const desk = { settings: { enabled: true } } as never;
const mission: DeskOpen = { kind: "card", card: { kind: "mission", mission: "m-39" } };
const output = (fields: Partial<DeskOutput>): DeskOutput => ({ id: "d4", kind: "doc", label: "plan.md", thumb: null, seen: false, pr_state: null, device_id: "local", checkout: "/repo", path: "/repo/plan.md", url: null, ...fields });

let sent: Parameters<DispatchFn>[0][] = [];
const actions = createActions((event) => {
  sent.push(event);
  return true;
});
const opens = () => sent.filter((event) => event.kind === "desk_view_open").map((event) => event.payload);
const shown = () => deskShown(useUiStore.getState().deskRoom, 1);

beforeEach(() => {
  useShellStore.setState({ rest, desk, agents: [], connection: "live", deskJobs: null });
  useUiStore.setState({ screen: { kind: "desk" }, deskRoom: DESK_ROOM_CLOSED, paneConversation: null });
  sent = [];
});
afterEach(() => {
  useUiStore.setState({ deskRoom: DESK_ROOM_CLOSED, paneConversation: null });
});
const file = (path: string): DeskOpen => ({ kind: "file", device_id: "local", root: "/repo", path });

describe("what Desk opens on its own desk", () => {
  it("opens a file of the left session's checkout as one event naming that checkout, the desk taking the session's place at the left (B10, B37, B38)", () => {
    actions.openDeskSession("p-session");
    sent = [];
    actions.deskOpen(file("/repo/web/token.ts"), { preview: true });
    actions.deskOpen(file("/repo/web/a.ts"), { beside: true });
    expect(opens()).toEqual([
      { kind: "file", thread: null, workspace_id: "w-repo", checkout_id: "repo", device_id: "local", path: "/repo/web/token.ts", preview: true, beside: false },
      { kind: "file", thread: null, workspace_id: "w-repo", checkout_id: "repo", device_id: "local", path: "/repo/web/a.ts", preview: false, beside: true },
    ]);
    expect(sent.map((event) => event.kind)).toEqual(["desk_view_open", "desk_view_open"]);
    expect([shown(), useUiStore.getState().deskRoom.left]).toEqual([true, { session: null, tree: null, expanded: false, views: false, opened: ["p-session"], cleared: [], opener: "content" }]);
  });

  it("opens a mission or a pull request as its card at the left, and opens no session for it (B10, B39)", () => {
    actions.deskOpen(mission);
    actions.deskOpen({ kind: "output", output: output({ id: "pr:2911", kind: "pr", label: "#2911", pr_state: "mergeable", device_id: null, checkout: null, path: null, url: "https://github.com/o/r/pull/2911" }) });
    expect(opens()).toEqual([{ kind: "card", thread: null, card: { kind: "mission", mission: "m-39" } }, { kind: "card", thread: null, card: { kind: "pull_request", workspace_id: "w-repo", number: 2911 } }]);
    expect([shown(), useUiStore.getState().deskRoom.left]).toEqual([true, { session: null, tree: null, expanded: false, views: false, opened: [], cleared: [], opener: "content" }]);
  });

  it("opens a View a session listed through the core, which marks it seen, and a file an answer named by its checkout (D-12, B11, B25)", () => {
    const listed = output({});
    useShellStore.setState({ deskJobs: { jobs: [{ id: "j1", outputs: [listed] }], workers: [], named: [], records: [], moved: [] } as never });
    actions.deskOpen({ kind: "output", output: listed });
    actions.deskOpen({ kind: "output", output: output({ id: "answer:1", device_id: null, checkout: null, path: "/repo/docs/x.md" }) });
    expect(opens()).toEqual([
      { kind: "output", thread: null, device_id: "local", checkout: "/repo", id: "d4", request_id: expect.stringMatching(/^follow:/) },
      { kind: "file", thread: null, workspace_id: "w-repo", checkout_id: "repo", device_id: "local", path: "/repo/docs/x.md", preview: false, beside: false },
    ]);
  });

  // Operator report 2026-12-22: a picture stands beside the conversation with no tab on the desk, so its 볼 것 row stayed
  // lit however often it was pressed.
  it("tells the core a picture's View was looked at, pressed as the View or by its path, and says nothing of one already seen", () => {
    const shot = output({ id: "d9", kind: "image", label: "shot.jpg", checkout: "hide:desk", path: "/repo/shots/shot.jpg" });
    const other = output({ id: "d2", kind: "image", label: "other.jpg", checkout: "hide:desk", path: "/repo/shots/other.jpg" });
    const looked = { schema_version: 2, kind: "desk_output_seen", payload: { device_id: "local", checkout: "hide:desk", id: "d9" } };
    const list = (files: DeskOutput[]) => useShellStore.setState({ deskJobs: { jobs: [], workers: [], named: [], records: [], moved: [], glance: { files } } as never });
    list([shot, other]);
    actions.deskOpen({ kind: "output", output: shot, listed: true }, { from: "room" });
    expect(sent).toEqual([looked]);
    expect(useUiStore.getState().deskRoom.picture).toMatchObject({ file: { path: "/repo/shots/shot.jpg" } });
    sent = [];
    actions.deskOpen(file("/repo/shots/shot.jpg"), { from: "room" });
    expect(sent).toEqual([looked]);
    sent = [];
    list([{ ...shot, seen: true }, other]);
    actions.deskOpen({ kind: "output", output: { ...shot, seen: true }, listed: true }, { from: "room" });
    actions.deskOpen(file("/repo/shots/shot.jpg"), { from: "room" });
    expect(sent).toEqual([]);
  });

  // Operator request 2026-11-27 (mission-109): the core places a session's View on Desk's desk under a display id the
  // window cannot know ahead, so the open names itself and the keyboard follows the display its receipt names.
  it("names a session's View it opens, and the keyboard waits for the display the core's receipt names on Desk's desk", () => {
    const listed = output({});
    useShellStore.setState({ deskJobs: { jobs: [{ id: "j1", outputs: [listed] }], workers: [], named: [], records: [], moved: [] } as never });
    actions.deskOpen({ kind: "output", output: listed });
    const request = opens()[0]!.request_id as string;
    expect(useUiStore.getState().viewFocusRequest).toEqual({ workspace: workspaceKey({ device_id: "local", path: "hide:desk" }), browserOpen: request });
  });

  // Operator decision 2026-12-02 (mission-123): Desk and a terminal give the same result, so an HTML file Desk opens,
  // from the Explorer, a session's words or a closed View's tile, is its page, as a terminal's click on it opens one.
  it("sends an HTML file of a checkout as any file, from a path or a session's output, for the core to show as its page, the keyboard following the View that shows it", () => {
    actions.deskOpen(file("/repo/out/mockup.html"), { preview: true });
    actions.deskOpen({ kind: "output", output: output({ id: "gone", kind: "page", label: "mockup.html", checkout: null, path: "/repo/out/mockup.html" }) });
    expect(opens()).toEqual([
      { kind: "file", thread: null, workspace_id: "w-repo", checkout_id: "repo", device_id: "local", path: "/repo/out/mockup.html", preview: true, beside: false },
      { kind: "file", thread: null, workspace_id: "w-repo", checkout_id: "repo", device_id: "local", path: "/repo/out/mockup.html", preview: false, beside: false },
    ]);
    expect(useUiStore.getState().viewFocusRequest).toEqual({ workspace: workspaceKey({ device_id: "local", path: "hide:desk" }), opened: { path: "/repo/out/mockup.html", kind: "file", committed: null } });
    // Its source, where the caller chose it as the Workspace's Explorer and ⌘P do.
    sent = [];
    actions.deskOpen(file("/repo/out/mockup.html"), { preview: true, source: true });
    expect(opens()).toEqual([{ kind: "file", thread: null, workspace_id: "w-repo", checkout_id: "repo", device_id: "local", path: "/repo/out/mockup.html", preview: true, beside: false, source: true }]);
  });

  // Operator decision 2026-12-04: each thread has its own desk; an open in a thread names it, so the core brings that
  // thread's desk in front and puts the open on it, and the keyboard follows the View that shows it on that desk.
  it("opens on the desk of the thread the room shows, naming the thread, and follows the View there", () => {
    useUiStore.setState({ deskRoom: { ...DESK_ROOM_CLOSED, tab: "threads", thread: 12, shown: true } });
    actions.deskOpen(mission);
    actions.deskOpen(file("/repo/out/mockup.html"));
    expect(opens()).toEqual([
      { kind: "card", thread: 12, card: { kind: "mission", mission: "m-39" } },
      { kind: "file", thread: 12, workspace_id: "w-repo", checkout_id: "repo", device_id: "local", path: "/repo/out/mockup.html", preview: false, beside: false },
    ]);
    expect(useUiStore.getState().viewFocusRequest).toEqual({ workspace: workspaceKey({ device_id: "local", path: "hide:desk/thread/12" }), opened: { path: "/repo/out/mockup.html", kind: "file", committed: null } });
  });

  it("opens nothing, and says so only in the log, for a file outside every checkout or while Desk is off", () => {
    actions.deskOpen({ kind: "file", device_id: "local", root: "/elsewhere", path: "/elsewhere/x.md" });
    expect(deskOpenSend(rest, { kind: "file", device_id: "local", root: "/elsewhere", path: "/elsewhere/x.md" }, () => false)).toEqual({ refused: "desk file: its checkout is not registered" });
    useShellStore.setState({ desk: { settings: { enabled: false } } as never });
    actions.deskOpen(file("/repo/a.ts"));
    expect(opens()).toEqual([]);
    expect(shown()).toBe(false);
  });

  it("opens the tree of the left session's checkout in the left's column with no event and closes it on a second press (B37)", () => {
    actions.openDeskSession("p-session");
    sent = [];
    actions.deskToggleExplorer();
    expect(useUiStore.getState().deskRoom.left).toEqual({ session: { pane: "p-session", terminal: true }, tree: { pane: "p-session" }, expanded: false, views: false, opened: ["p-session"], cleared: [], opener: "content" });
    actions.deskToggleExplorer();
    expect(useUiStore.getState().deskRoom.left?.tree).toBeNull();
    expect(sent).toEqual([]);
  });

  // Doop 12-04 ⑨, 3: on a thread's replies tab the chord (⇧⌘E, `toggle_lane_explorer`) is that tab's 파일, which knows
  // the thread's projects; it asks the tab and moves nothing itself.
  it("hands the Explorer chord on a thread's replies tab to that tab's 파일, moving no room and sending nothing", () => {
    const replies = { ...DESK_ROOM_CLOSED, tab: "threads" as const, thread: 7, shown: true };
    useUiStore.setState({ deskRoom: replies });
    const before = useUiStore.getState().deskFilesRequest;
    actions.deskToggleExplorer();
    expect([useUiStore.getState().deskFilesRequest - before, useUiStore.getState().deskRoom, sent]).toEqual([1, replies, []]);
  });

  it("keeps the desk shown through a session change, and hides it with its tabs kept (B13, B18)", () => {
    actions.deskOpen(mission);
    expect(shown()).toBe(true);
    actions.openDeskSession("p-session");
    expect(shown()).toBe(true);
    actions.deskHideDesk();
    expect(shown()).toBe(false);
    // Opening anything again shows the desk with every tab it holds (B9).
    actions.deskOpen(mission);
    expect(shown()).toBe(true);
  });

  // Operator decision 2026-12-01: ⌘J in Desk shows the session's own terminal at the left, Desk staying; leaving Desk
  // gives the terminal back to its tab and folds the left, and in that tab the same chord toggles the pane's
  // conversation (pane conversation B10). A session opened on its conversation is turned to its terminal.
  it("shows the session's terminal in place at the left, then toggles the pane's conversation in its own tab (B26, pane conversation B10)", () => {
    actions.deskOpen(mission);
    actions.openDeskSession("p-session", { terminal: false });
    actions.deskTerminal();
    expect(useUiStore.getState().screen).toEqual({ kind: "desk" });
    expect(useUiStore.getState().deskRoom.left).toEqual({ session: { pane: "p-session", terminal: true }, tree: null, expanded: false, views: false, opened: ["p-session"], cleared: [], opener: "content" });
    useUiStore.getState().setScreen({ kind: "workspace" });
    // Leaving the room folds its left; the panel stays on 파일, where the session stood (mission-168).
    const left = { ...DESK_ROOM_CLOSED, tab: "files" as const, shown: true };
    expect(useUiStore.getState().deskRoom).toEqual(left);
    useShellStore.setState({ focusedPaneId: "p-session", agents: [{ pane_id: "p-session", thread_capability: "ready", thread_identity: "session-one" }] as never });
    actions.deskTerminal();
    expect(useUiStore.getState().screen).toEqual({ kind: "workspace" });
    expect(useUiStore.getState().deskRoom).toEqual(left);
    expect(useUiStore.getState().paneConversation).toEqual({ paneId: "p-session", session: "session-one" });
    actions.deskTerminal();
    expect(useUiStore.getState().paneConversation).toBeNull();
    actions.openDesk();
    expect(useUiStore.getState().deskRoom).toEqual(left);
  });

  it("goes to a sidebar row's own tab from Hide Bot's room, asking the core nothing and opening nothing beside it (PRD Hide Bot 2 B22)", () => {
    const calls: unknown[] = [];
    configureDeskThreadCalls((event) => {
      calls.push(event);
      return true;
    });
    sent = [];
    actions.openSidebarRow("p-session");
    configureDeskThreadCalls(null);
    expect(calls).toEqual([]);
    expect(useUiStore.getState().deskRoom.left).toBeNull();
    expect(sent.map((event) => event.kind)).not.toContain("desk_view_open");
    expect(sent.length).toBeGreaterThan(0);
  });
});
