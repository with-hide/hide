import { describe, expect, it } from "vitest";
import { paneList, type PaneListInput } from "./paneList";
import type { AgentRow, Mission, MissionNode, OpenedView, SessionPull, ViewDisplaySnapshot } from "./snapshot";

// The list beside a Workspace's desk (operator decision 2026-12-11, mockup ②-b): a Hide Bot thread's list for the session
// in use, its Views in its own 볼 것, its children as the sessions it started, its mission, its pull requests, and the
// tabs the operator opened at the foot. The expected lines are the mockup's, written out here, not read back from the module.

const pull = (number: number): SessionPull => ({ url: `https://github.com/o/r/pull/${number}`, number, title: `PR ${number}`, state: "pending", own: true, holders: [], stale: false, last_read_at_unix_ms: null, reference: null });
const row = (pane: string, extra: Partial<AgentRow> = {}): AgentRow => ({ pane_id: pane, identity_label: `agent ${pane}`, agent_kind: "claude", mark: "going", state: { tree_rank: 0 }, ...extra }) as AgentRow;
const view = (pane: string, id: string, path = `/repo/${id}.md`): OpenedView => ({ pane_id: pane, view_id: id, kind: "file", label: `${id}.md`, path, comments: 0 });
const tab = (id: string, kind: ViewDisplaySnapshot["kind"], owner: string | null = null, path = kind === "file" ? `/repo/${id}` : ""): ViewDisplaySnapshot => ({ id, tab_id: null, path, label: id, kind, committed: null, preview: false, state: "open", reason: null, ...(owner ? { owner_pane: owner } : {}) });
const rows = (...list: AgentRow[]) => new Map(list.map((one) => [one.pane_id, one]));
const MISSION = { id: "mission-41", title: "settings tabs", conductor: { pane_id: "p1" }, nodes: [{ key: "a", pane_id: "w1" }] as MissionNode[] } as Mission;

function input(extra: Partial<PaneListInput> = {}): PaneListInput {
  return { pane: { id: "p1", title: "zsh" }, rows: new Map(), views: [], mission: null, words: (mark) => `word:${mark}`, desk: null, ...extra };
}

describe("the list beside a Workspace's desk", () => {
  it("lists the session's own Views, its children as its sessions, a worker under its mission, and its pull requests newest first", () => {
    const parent = row("p1", { lineage_child_pane_ids: ["c1", "w1"], pulls: { pulls: [pull(7), pull(9)] } as AgentRow["pulls"] });
    const list = paneList(input({
      rows: rows(parent, row("c1", { mark: "turn" }), row("w1"), row("p2")),
      views: [view("p1", "a"), view("p2", "b"), view("p1", "c")],
      mission: MISSION,
    }))!;
    expect(list.views.map((one) => one.view_id)).toEqual(["a", "c"]);
    expect(list.model.missions.map((one) => [one.mission.id, one.sessions.map((session) => session.pane)])).toEqual([["mission-41", ["w1"]]]);
    expect(list.model.work.map((one) => [one.pane, one.mark, one.words])).toEqual([["c1", "turn", "word:turn"]]);
    expect(list.model.pulls.map((one) => one.number)).toEqual([9, 7]);
    // Two Views, a mission and its worker, one session, two pull requests.
    expect(list.count).toBe(2 + 2 + 1 + 2);
  });

  it("puts the tabs the operator opened at the foot, newest first, and leaves out the panes' own tabs and a file its Views show", () => {
    const list = paneList(input({
      rows: rows(row("p1")),
      views: [view("p1", "owned", "/repo/owned")],
      desk: { device_id: "mac", path: "/repo", displays: [tab("notes.md", "file"), tab("owned", "file", "p1"), tab("other", "file", "p2"), tab("docs", "browser"), tab("plan.md", "file"), tab("again", "file", null, "/repo/owned")] },
    }))!;
    expect(list.model.files.map((one) => one.id)).toEqual(["plan.md", "notes.md"]);
    expect(list.model.browser.map((one) => one.id)).toEqual(["docs"]);
  });

  // The core's snapshot of the verifier's case (review of PR 3917, R1): the operator opened a file's changes from Changes.
  it("lists the changes the operator opened, even of a file the session's View shows, under 파일", () => {
    const changes: ViewDisplaySnapshot = { ...tab("d9", "diff", null, "/repo/operator.txt"), label: "operator.txt", committed: false };
    const sameFile: ViewDisplaySnapshot = { ...tab("d10", "diff", null, "/repo/a.md"), label: "a.md", committed: false };
    const list = paneList(input({ rows: rows(row("p1")), views: [view("p1", "a")], desk: { device_id: "mac", path: "/repo", displays: [changes, sameFile] } }))!;
    expect(list.model.files.map((one) => one.id)).toEqual(["d10", "d9"]);
  });

  it("names a shell by its title, its Views opened from its links listed", () => {
    const list = paneList(input({ views: [view("p1", "page")] }))!;
    expect([list.name, list.agent, list.views.length]).toEqual(["zsh", null, 1]);
  });

  it("is no list while the session made nothing, whatever the operator opened on the desk, or while the tab has no session", () => {
    const desk = { device_id: "mac", path: "/repo", displays: [tab("notes.md", "file"), tab("docs", "browser")] };
    expect(paneList(input({ rows: rows(row("p1")), desk }))).toBeNull();
    expect(paneList(input({ pane: null, views: [view("p1", "a")] }))).toBeNull();
  });
});
