import { afterEach, describe, expect, it } from "vitest";
import { RICH } from "./gallery/cmdkSceneData";
import { initializeInterfaceI18n } from "./i18n/instance";
import { observePaletteVisit, recentPaletteVisits, resetRecent } from "./recent";
import { botSearchEntries, filterEntries, searchEntries } from "./search";
import { detailOf } from "./searchDetail";
import { emptySearchSections, paletteNeedsYou } from "./searchStart";
import type { DeskJob, DeskSection, DeskThreadsSection, DeskThreadRow, SnapshotRest } from "./snapshot";

const { t } = initializeInterfaceI18n("en");
const row: DeskThreadRow = {
  number: 8, bot: "deploy", opener: { kind: "operator" }, at_unix_ms: 5, last_at_unix_ms: 25,
  agent: null, title: "Launch notes", text: "Launch notes\nCheck the migration stanza.", text_cut: false, files: 0,
  attachments: [], preview: { kind: "text", text: "Migration is ready." }, summary: null, replies: 2, sessions: 1,
  state: "working", wait: null, unread: true, mark: "going", mark_read: false, blocked: null, rev: 2,
};
const desk = { bots: [{ id: "hide", default: true, name: "Hide", look: null, photo: null },
  { id: "deploy", default: false, name: "Deploy", look: null, photo: null }] } as DeskSection;
const threads: DeskThreadsSection = {
  rows: [row], more: false, live_rows: [], live_more: 0, sweep_rev: 0, counts: { asking: 0, reads: 0, active: 1 },
  asking: [], active: [8], unread: true, asks: [], unreadable: false,
  bots: [{ bot: "deploy", unread: true, turn: true, counts: { asking: 0, reads: 0, active: 1 }, more: false }],
};

describe("command palette start and bot matches", () => {
  afterEach(resetRecent);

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

  it("folds visits to two children into the newest ancestor's row and keeps three mixed visits", () => {
    const rest = structuredClone(RICH);
    const agents = rest.navigator!.agents!;
    const child = agents.find((agent) => agent.pane_id === "p-child")!;
    Object.assign(child, { delegated: true, lineage_path_pane_ids: ["p-parent"] });
    agents.push({ ...child, id: "child-2", pane_id: "child-2" });
    const entries = [...searchEntries(rest, t), ...botSearchEntries(desk, threads, { items: [], tiles: [] }, t)];
    const visits = [
      { id: "agent:p-child", at: 61 }, { id: "thread:8", at: 60 }, { id: "agent:child-2", at: 59 },
      { id: "checkout:c-main", at: 58 }, { id: "agent:p-dag", at: 57 }, { id: "agent:p-parent", at: 56 },
    ];
    const sections = emptySearchSections({ rest, entries, visits, needsYou: [], project: { id: "w1", device: "local" }, expanded: false, t });
    expect(sections.map((section) => section.group.id)).toEqual(["recent", "bots", "front-project", "commands"]);
    expect(sections[0]?.caption).toBe("Newest first");
    expect(sections[0]?.entries[0]?.subtitle).toBe(sections[0]?.entries[0]?.place ?? "");
    expect(sections[0]?.entries.map(({ id, foldedChildren, visitedAt }) => [id, foldedChildren, visitedAt])).toEqual([
      ["agent:p-parent", 2, 61], ["thread:8", undefined, 60], ["checkout:c-main", undefined, 58],
    ]);
    expect(sections.at(-1)?.entries.map((entry) => entry.title)).toEqual(["New session"]);
  });

  it("uses a bot-owned session's thread as its recent parent", () => {
    const entries = [...searchEntries(RICH, t), ...botSearchEntries(desk, threads, { items: [], tiles: [] }, t)];
    const jobs = [{ pane_id: "p-dag", thread: 8 }] as DeskJob[];
    const sections = emptySearchSections({ rest: RICH, entries, visits: [{ id: "agent:p-dag", at: 7 }],
      needsYou: [], project: null, expanded: false, jobs, t });
    expect(sections[0]?.entries[0]).toMatchObject({ id: "thread:8", foldedChildren: 1, visitedAt: 7 });
  });

  it("keeps manual work and removes known mission branches from both empty groups", () => {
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
    rest.ui_state = { recent_checkouts: [{ device_id: "local", checkout_id: "validate", project_name: "hide", branch: "validate" }] } as SnapshotRest["ui_state"];
    const entries = searchEntries(rest, t);
    const start = (expanded: boolean) => emptySearchSections({
      rest, entries, visits: [{ id: "checkout:validate", at: 15 }], needsYou: [], project: { id: "w1", device: "local" }, expanded, t,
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
      ask: { id: "q" + number, title: "Question " + number, bot: "deploy", thread: number, device_id: "local", since_unix_ms: number, ask: { kind: "question" as const, line: "Can you confirm?" } },
    }));
    const rows = paletteNeedsYou(rest, rest.navigator!.agents!, asks, searchEntries(rest, t), desk, t);
    expect(rows.map((entry) => entry.title)).toEqual(["#4 Question 4", "#3 Question 3", "#2 Question 2"]);
    expect(rows[0]?.thread).toMatchObject({ number: 4, bot: "deploy", reply: true });
    expect(rows[0]?.subtitle).toBe("Deploy · Can you confirm?");
  });

  it("ages actual thread visits, drops the oldest past the cap and does not move a thread on an unchanged screen", () => {
    for (let number = 1; number <= 51; number += 1) {
      observePaletteVisit(null, { kind: "desk" }, { thread: number, left: null }, number);
    }
    observePaletteVisit(null, { kind: "desk" }, { thread: 51, left: null }, 100);
    const visits = recentPaletteVisits();
    expect(visits).toHaveLength(50);
    expect(visits[0]).toEqual({ id: "thread:51", at: 51 });
    expect(visits.at(-1)).toEqual({ id: "thread:2", at: 2 });
  });
});
