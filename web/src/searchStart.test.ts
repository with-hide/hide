import { afterEach, describe, expect, it } from "vitest";
import { RICH } from "./gallery/cmdkSceneData";
import { initializeInterfaceI18n } from "./i18n/instance";
import { observePaletteVisit, recentPaletteVisits, resetRecent } from "./recent";
import { botEntries, filterEntries, searchEntries, threadEntries } from "./search";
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
  rows: [row], more: false, live_rows: [], live_more: 0, sweep_rev: 0, counts: { asking: 0, active: 1 },
  asking: [], active: [8], unread: true, asks: [], unreadable: false,
  bots: [{ bot: "deploy", unread: true, turn: true, counts: { asking: 0, active: 1 }, more: false }],
};

describe("command palette start and bot matches", () => {
  afterEach(resetRecent);

  it("finds the loaded thread by title, number or first post and draws the same dot as its bot", () => {
    const entries = [...botEntries(desk, threads), ...threadEntries(threads, desk)];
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
    const entries = [...searchEntries(rest, t), ...threadEntries(threads, desk), ...botEntries(desk, threads)];
    const visits = [
      { id: "agent:p-child", at: 61 }, { id: "thread:8", at: 60 }, { id: "agent:child-2", at: 59 },
      { id: "checkout:c-main", at: 58 }, { id: "agent:p-dag", at: 57 }, { id: "agent:p-parent", at: 56 },
    ];
    const sections = emptySearchSections({ rest, entries, visits, needsYou: [], project: { id: "w1", device: "local" }, expanded: false, ask: true, t });
    expect(sections.map((section) => section.group.id)).toEqual(["recent", "bots", "front-project", "commands"]);
    expect(sections[0]?.entries.map(({ id, foldedChildren, visitedAt }) => [id, foldedChildren, visitedAt])).toEqual([
      ["agent:p-parent", 2, 61], ["thread:8", undefined, 60], ["checkout:c-main", undefined, 58],
    ]);
    expect(sections.at(-1)?.entries.map((entry) => entry.title)).toEqual(["New session", "Ask Hide"]);
  });

  it("uses a bot-owned session's thread as its recent parent", () => {
    const entries = [...searchEntries(RICH, t), ...threadEntries(threads, desk)];
    const jobs = [{ pane_id: "p-dag", thread: 8 }] as DeskJob[];
    const sections = emptySearchSections({ rest: RICH, entries, visits: [{ id: "agent:p-dag", at: 7 }],
      needsYou: [], project: null, expanded: false, ask: true, jobs, t });
    expect(sections[0]?.entries[0]).toMatchObject({ id: "thread:8", foldedChildren: 1, visitedAt: 7 });
  });

  it("omits proven mission and delegation work, keeps a manual check branch and expands beyond three", () => {
    const rest = structuredClone(RICH);
    const workspace = rest.navigator!.workspaces![0]!;
    const checkout = workspace.checkouts.find((one) => one.id === "c-sand")!;
    const child = rest.navigator!.agents!.find((one) => one.pane_id === "p-child")!;
    Object.assign(child, { delegated: true, lineage_worktree_badge: checkout.label });
    workspace.checkouts.push(...["playground", "check-by-hand", "validate", "fix-flow"].map((branch) => ({
      ...checkout, branch, id: branch, label: branch, path: "/repo.worktrees/" + branch, tabs: [], pull_request: null,
    })));
    rest.missions = { items: [{ workspace_id: "w1", device_id: "local", nodes: [{ kind: "change", branch: "validate" }] }] } as SnapshotRest["missions"];
    const entries = searchEntries(rest, t);
    const start = (expanded: boolean) => emptySearchSections({ rest, entries, visits: [], needsYou: [], project: { id: "w1", device: "local" }, expanded, ask: true, t })
      .find((section) => section.group.id === "front-project")!.entries.map((entry) => entry.id);
    expect(start(false)).toEqual(["pr:w1:260", "checkout:c-main", "checkout:playground", "command:more-project"]);
    expect(start(true)).toEqual([...start(false), "checkout:check-by-hand", "checkout:fix-flow"]);
    expect(filterEntries(entries, "validate").map((entry) => entry.id)).toContain("checkout:validate");
    expect(filterEntries(entries, "mailbox-sandbox-letters").map((entry) => entry.id)).toContain("checkout:c-sand");
  });

  it("caps sidebar lines at three and keeps the question of a bot in their order", () => {
    const rest = structuredClone(RICH);
    const asks = [1, 2, 3, 4].map((number) => ({
      kind: "desk" as const, group: "needs_you" as const,
      ask: { id: "q" + number, title: "Question " + number, bot: "deploy", thread: number, device_id: "local", since_unix_ms: number, ask: { kind: "question" as const, line: "Can you confirm?" } },
    }));
    const rows = paletteNeedsYou(rest, rest.navigator!.agents!, asks, searchEntries(rest, t), desk, threads, t);
    expect(rows.map((entry) => entry.title)).toEqual(["#4 Question 4", "#3 Question 3", "#2 Question 2"]);
    expect(rows[0]?.thread).toMatchObject({ number: 4, bot: "deploy", reply: true });
    expect(rows[0]?.subtitle).toBe("Deploy · Can you confirm?");
  });

  it("ages actual thread visits, drops the oldest past the cap and does not move a thread on an unchanged screen", () => {
    for (let number = 1; number <= 51; number += 1) {
      observePaletteVisit(null, { kind: "desk" }, { thread: number, session: null }, number);
    }
    observePaletteVisit(null, { kind: "desk" }, { thread: 51, session: null }, 100);
    const visits = recentPaletteVisits();
    expect(visits).toHaveLength(50);
    expect(visits[0]).toEqual({ id: "thread:51", at: 51 });
    expect(visits.at(-1)).toEqual({ id: "thread:2", at: 2 });
  });
});
