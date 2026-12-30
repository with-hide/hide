import { describe, expect, it } from "vitest";
import { DESK_ROOM_CLOSED } from "./deskRoom";
import { requestWith, RICH } from "./gallery/cmdkSceneData";
import { initializeInterfaceI18n } from "./i18n/instance";
import { botSearchEntries, filterEntries, searchEntries, type SearchEntry } from "./search";
import { detailOf } from "./searchDetail";
import { conversationsInFront, emptySearchSections, paletteNeedsYou } from "./searchStart";
import type { DeskJob, DeskSection, DeskThreadsSection, DeskThreadRow, RequestSender, SnapshotRest } from "./snapshot";

const { t } = initializeInterfaceI18n("en");
const row: DeskThreadRow = {
  number: 8, bot: "deploy", opener: { kind: "operator" }, at_unix_ms: 5, last_at_unix_ms: 25,
  agent: null, title: "Launch notes", text: "Launch notes\nCheck the migration stanza.", text_cut: false, files: 0,
  attachments: [], preview: { kind: "text", text: "Migration is ready." }, summary: null, replies: 2, sessions: 1,
  state: "working", wait: null, unread: true, mark: "going", mark_read: false, blocked: null, rev: 2, projects: [], running: 0, waiting_since_unix_ms: null, moved_at_unix_ms: 25,
};
const desk = { bots: [{ id: "hide", default: true, name: "Hide", look: null, photo: null },
  { id: "deploy", default: false, name: "Deploy", look: null, photo: null }] } as DeskSection;
const threads: DeskThreadsSection = {
  rows: [row], more: false, live_rows: [], live_more: 0, sweep_rev: 0, counts: { asking: 0, reads: 0, active: 1 },
  asking: [], active: [8], unread: true, asks: [], unreadable: false,
  bots: [{ bot: "deploy", unread: true, turn: true, counts: { asking: 0, reads: 0, active: 1 }, more: false, desk: 4_503_599_627_370_497, conversation: null, rows_rev: 1, parts: [], listed: 0, opened: { room: 0, automation: 0, outside: 0 }, outside: [], outside_unread: false }], sources: [], resting: [], reads: [],
};

describe("command palette start and bot matches", () => {
  it("finds the loaded thread by title, number or first post and draws the same dot as its bot", () => {
    const entries = botSearchEntries(desk, threads, { items: [], tiles: [] }, t);
    for (const query of ["Launch notes", "#8", "8", "migration stanza"]) {
      expect(filterEntries(entries, query)[0]).toMatchObject({ id: "thread:8", title: "#8 Launch notes", subtitle: "Deploy", botDot: "turn", group: { id: "threads" } });
    }
    expect(filterEntries(entries, "Deploy").map((entry) => entry.id)).toEqual(["bot:deploy"]);
    const detail = detailOf(null, entries.at(-1)!, 26, t, "en");
    expect(detail.tags).toEqual(["Deploy", "2 replies", "1 session"]);
    expect(detail.facts.map((fact) => fact[1])).toEqual(["Launch notes\nCheck the migration stanza.", "Migration is ready."]);
  });

  /** `pane` asked something by the operator, or by another agent, at `at`. */
  const ask = (rest: SnapshotRest, pane: string, at: number, sender: RequestSender = { kind: "operator" }) => {
    const agent = rest.navigator!.agents!.find((one) => one.pane_id === pane)!;
    agent.request = { ...requestWith("working", []), request: { text: "go on", cut: false, images: 0, at_unix_ms: at, sender } };
  };
  const recent = (sections: ReturnType<typeof emptySearchSections>) => sections.find((section) => section.group.id === "recent")?.entries ?? [];
  const start = (rest: SnapshotRest, section: DeskThreadsSection, extra: Partial<Parameters<typeof emptySearchSections>[0]> = {}) => emptySearchSections({
    rest, entries: [...searchEntries(rest, t), ...botSearchEntries(desk, section, { items: [], tiles: [] }, t)],
    front: [], needsYou: [], project: null, expanded: false, t, ...extra,
  });

  it("lists sessions, threads and a bot's own conversation by the operator's last ask, and no branch or thing only another agent asked", () => {
    const rest = structuredClone(RICH);
    ask(rest, "p-parent", 40);
    ask(rest, "p-dag", 90, { kind: "agent" });
    const section = structuredClone(threads);
    // A finished answer over a session at work is one to read, as 읽을 것 lists it.
    section.rows = [{ ...row, mark: "done", operator_at_unix_ms: 60 }, { ...row, number: 9, opener: { kind: "automation", id: "a", name: "Daily", day: "12-22" } }];
    section.bots![0]!.conversation = { ...row, number: 700, source: "conversation", title: "Deploy", operator_at_unix_ms: 50 };
    const sections = start(rest, section, { project: { id: "w1", device: "local" } });
    expect(sections.map((one) => one.group.id)).toEqual(["recent", "bots", "front-project", "commands"]);
    expect(sections[0]?.caption).toBe("Last asked first");
    expect(recent(sections).map(({ id, title, subtitle, at, status }) => [id, title, subtitle, at, status?.label])).toEqual([
      ["thread:8", "#8 Launch notes", "Deploy", 60, "New reply"],
      ["thread:700", "Deploy", "Conversation", 50, "Working"],
      ["agent:p-parent", "codex workspace-write 원인 조사", "hide › main", 40, "Working"],
    ]);
    expect(sections.at(-1)?.entries.map((entry) => entry.title)).toEqual(["New session"]);
  });

  it("keeps five, without the conversations in front or the ones standing in Needs You", () => {
    const rest = structuredClone(RICH);
    const section = structuredClone(threads);
    section.rows = Array.from({ length: 9 }, (_, index) => ({ ...row, number: index + 1, operator_at_unix_ms: index + 1 }));
    const needsYou = [{ id: "q8", kind: "thread", title: "", subtitle: "", group: { id: "needs-you", label: "work.group.needs_you" }, thread: { number: 8, bot: "deploy" } }] as SearchEntry[];
    expect(recent(start(rest, section, { front: ["thread:9"], needsYou })).map((entry) => entry.id)).toEqual(["thread:7", "thread:6", "thread:5", "thread:4", "thread:3"]);
  });

  it("folds the delegated sessions the operator wrote to into what started them, a session or a bot's thread", () => {
    const rest = structuredClone(RICH);
    const agents = rest.navigator!.agents!;
    const child = agents.find((agent) => agent.pane_id === "p-child")!;
    Object.assign(child, { delegated: true, lineage_path_pane_ids: ["p-parent"] });
    agents.push({ ...child, id: "child-2", pane_id: "child-2" });
    for (const [pane, at] of [["p-child", 61], ["child-2", 59], ["p-parent", 56], ["p-dag", 7]] as const) ask(rest, pane, at);
    const jobs = [{ pane_id: "p-dag", thread: 8 }] as DeskJob[];
    expect(recent(start(rest, threads, { jobs })).map(({ id, foldedChildren, at }) => [id, foldedChildren, at])).toEqual([
      ["agent:p-parent", 2, 61], ["thread:8", 1, 7],
    ]);
  });

  it("names the conversation in front on every screen, and none under Settings or the Overview", () => {
    const section = structuredClone(threads);
    section.bots![0]!.conversation = { ...row, number: 700, source: "conversation" };
    const rest = { focused: { pane_id: "p-dag" } } as unknown as SnapshotRest;
    const room = { ...DESK_ROOM_CLOSED, bot: "deploy" };
    const at = (ui: Partial<Parameters<typeof conversationsInFront>[1]>) => conversationsInFront(rest, { screen: { kind: "workspace" }, overviewOpen: false, searchOver: "none", deskRoom: room, ...ui }, section);
    expect(at({})).toEqual(["agent:p-dag"]);
    expect(at({ screen: { kind: "desk" } })).toEqual(["thread:700"]);
    expect(at({ screen: { kind: "desk" }, deskRoom: { ...room, thread: 8, left: { session: { pane: "p-child", terminal: false }, tree: null, expanded: false, views: false, opened: [], cleared: [], opener: "content" } } })).toEqual(["agent:p-child", "thread:8"]);
    expect(at({ searchOver: "settings" })).toEqual([]);
    expect(at({ overviewOpen: true })).toEqual([]);
  });

  it("keeps manual work and removes known mission branches from the empty project group", () => {
    const rest = structuredClone(RICH);
    const workspace = rest.navigator!.workspaces![0]!;
    const manual = workspace.checkouts.find((one) => one.id === "c-sand")!;
    const child = rest.navigator!.agents!.find((one) => one.pane_id === "p-child")!;
    Object.assign(child, { delegated: true, lineage_worktree_badge: manual.label });
    workspace.checkouts.push(...["playground", "check-by-hand", "validate", "fix-flow"].map((branch) => ({
      ...manual, branch, id: branch, label: branch, path: "/repo.worktrees/" + branch, tabs: [], pull_request: null,
    })));
    const pulls = workspace.pull_requests!;
    pulls.push({ ...pulls[0]!, number: 276, head_branch: "validate" });
    rest.missions = { items: [
      { workspace_id: "w1", device_id: "local", nodes: [{ kind: "change", branch: "validate" }] },
      { workspace_id: "w1", device_id: "remote", nodes: [{ kind: "change", branch: "fix-flow" }] },
    ] } as SnapshotRest["missions"];
    const entries = searchEntries(rest, t);
    const start = (expanded: boolean) => emptySearchSections({
      rest, entries, front: [], needsYou: [], project: { id: "w1", device: "local" }, expanded, t,
    });
    expect(start(false).map((section) => section.group.id)).toEqual(["front-project", "commands"]);
    expect(start(false)[0]?.caption).toBe("Branches 5 · PRs 2");
    const projectRows = (expanded: boolean) => start(expanded)[0]!.entries.map((entry) => entry.id);
    expect(projectRows(false)).toEqual(["pr:w1:275", "pr:w1:260", "checkout:c-main", "more:front-project"]);
    expect(projectRows(true)).toEqual([...projectRows(false), "checkout:c-sand", "checkout:playground", "checkout:check-by-hand", "checkout:fix-flow"]);
    expect(filterEntries(entries, "validate").map((entry) => entry.id)).toContain("checkout:validate");
    expect(filterEntries(entries, "276").map((entry) => entry.id)).toContain("pr:w1:276");
  });

  it("caps sidebar lines at three and keeps the question of a bot in their order", () => {
    const rest = structuredClone(RICH);
    const asks = [1, 2, 3, 4].map((number) => ({
      kind: "desk" as const, group: "needs_you" as const,
      ask: { id: "q" + number, title: "Question " + number, bot: "deploy", thread: number, device_id: "local", since_unix_ms: number, ask: { kind: "question" as const, line: "Can you confirm?" }, menu: { replies: 0, unread: false, running: 0 } },
    }));
    const rows = paletteNeedsYou(rest, rest.navigator!.agents!, asks, searchEntries(rest, t), desk, t);
    expect(rows.map((entry) => entry.title)).toEqual(["#4 Question 4", "#3 Question 3", "#2 Question 2"]);
    expect(rows[0]?.thread).toMatchObject({ number: 4, bot: "deploy", reply: true });
    expect(rows[0]?.subtitle).toBe("Deploy · Can you confirm?");
  });
});
