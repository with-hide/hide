import { describe, expect, it } from "vitest";
import { paneList, type PaneListInput } from "./paneList";
import type { AgentRow, Mission, OpenedView, SessionPull, ViewDisplaySnapshot } from "./snapshot";

// The list beside a Workspace's desk (operator decision 2026-12-11, mockup ⑤): each pane of the desk's Agent tab with
// what it made, the pane the operator is on open and the others folded, then the tabs the operator opened. The expected
// sections are the mockup's, written out here, not read back from the module.

const pull = (number: number): SessionPull => ({ url: `https://github.com/o/r/pull/${number}`, number, title: `PR ${number}`, state: "pending", own: true, holders: [], stale: false, last_read_at_unix_ms: null });

function row(pane: string, extra: Partial<AgentRow> = {}): AgentRow {
  return { pane_id: pane, identity_label: `agent ${pane}`, agent_kind: "claude", mark: "going", ...extra } as AgentRow;
}

const view = (pane: string, id: string, unseen = false): OpenedView => ({ pane_id: pane, view_id: id, kind: "file", label: `${id}.md`, path: `/repo/${id}.md`, comments: 0, ...(unseen ? { unseen: true } : {}) });
const tab = (id: string, kind: ViewDisplaySnapshot["kind"], owner: string | null = null): ViewDisplaySnapshot => ({ id, tab_id: null, path: kind === "file" ? `/repo/${id}` : "", label: id, kind, committed: null, preview: false, state: "open", reason: null, ...(owner ? { owner_pane: owner } : {}) });
const MISSION = { id: "mission-41", title: "settings tabs" } as Mission;

function input(extra: Partial<PaneListInput> = {}): PaneListInput {
  return { panes: [], open: null, rows: new Map(), views: [], mission: () => null, words: (mark) => `word:${mark}`, displays: [], ...extra };
}

const rows = (...list: AgentRow[]) => new Map(list.map((one) => [one.pane_id, one]));
const shape = (model: ReturnType<typeof paneList>) => model.sections.map((section) => `${section.pane}:${section.open ? "open" : "folded"}:${section.count}`);

describe("the list beside a Workspace's desk", () => {
  it("lists the tab's panes in its order, the pane the operator is on open and each other folded with its count", () => {
    const model = paneList(input({
      panes: [{ id: "p1", title: "" }, { id: "p2", title: "" }, { id: "p3", title: "" }],
      open: "p2",
      rows: rows(row("p1", { pulls: { pulls: [pull(7)] } as AgentRow["pulls"] }), row("p2"), row("p3")),
      views: [view("p2", "a"), view("p2", "b"), view("p1", "c")],
      mission: (pane) => (pane === "p2" ? MISSION : null),
    }));
    // p3 made nothing, so it is not drawn, as a thread's empty group is not.
    expect(shape(model)).toEqual(["p1:folded:2", "p2:open:3"]);
    expect(model.sections[1]?.views.map((one) => one.view_id)).toEqual(["a", "b"]);
    expect(model.sections[1]?.mission?.id).toBe("mission-41");
    expect(model.count).toBe(2 + 2 + 3);
  });

  it("lists a pane's children under it in its children chip's order, with their marks and the task list's words", () => {
    const parent = row("p1", { lineage_child_pane_ids: ["c2", "c1"] });
    const model = paneList(input({
      panes: [{ id: "p1", title: "" }],
      open: "p1",
      rows: rows(parent, row("c1", { mark: "turn", state: { tree_rank: 0 } } as Partial<AgentRow>), row("c2", { mark: "going", state: { tree_rank: 1 } } as Partial<AgentRow>)),
    }));
    expect(model.sections[0]?.children.map((child) => [child.pane, child.mark, child.words])).toEqual([["c1", "turn", "word:turn"], ["c2", "going", "word:going"]]);
  });

  it("puts the tabs no pane owns at the foot, newest first, and leaves a pane's own tabs to its section", () => {
    const model = paneList(input({
      panes: [{ id: "p1", title: "" }],
      rows: rows(row("p1")),
      views: [view("p1", "owned")],
      displays: [tab("notes.md", "file"), tab("owned", "file", "p1"), tab("docs", "browser"), tab("plan.md", "file"), tab("map", "card")],
    }));
    expect(model.files.map((one) => one.id)).toEqual(["plan.md", "notes.md"]);
    expect(model.browser.map((one) => one.id)).toEqual(["docs"]);
    expect(model.count).toBe(1 + 1 + 3);
  });

  it("names a shell by its title and marks it to look at while a View it opened from a link is not looked at", () => {
    const model = paneList(input({ panes: [{ id: "s1", title: "zsh" }], views: [view("s1", "page", true)] }));
    expect(model.sections.map((section) => [section.name, section.agent, section.mark])).toEqual([["zsh", null, "look"]]);
  });

  it("holds no line, and so draws no column, while no pane made anything, whatever the operator opened on the desk", () => {
    const model = paneList(input({ panes: [{ id: "p1", title: "" }], open: "p1", rows: rows(row("p1")), displays: [tab("notes.md", "file"), tab("docs", "browser")] }));
    expect(model.count).toBe(0);
  });
});
