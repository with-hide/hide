import { describe, expect, it } from "vitest";
import { examplePost, exampleProject } from "./deskExamples";
import type { Checkout, SnapshotRest } from "./snapshot";
import { blankCheckout, blankPane } from "./blankRows";

// Expected answers are the operator's decision of 2026-12-09 (Hide Bot thread 60, Q1 B): a room's examples name a
// project once Hide lists one, as a chip the operator sees in the post: the bot's start folder, else the project of the
// place the operator was in last, else the first project; with none, the examples that need no project.

const checkout = (id: string, path: string, pane: string): Checkout => ({ ...blankCheckout(),
  id, workspace_id: `w-${id}`, path, label: id, branch: null, purpose: null, is_worktree: false, is_primary: true, exists: true, has_panes: true, pull_request: null, agent_scope: undefined as never, next_tab_label: "Tab 2",
  tabs: [{ id: `t-${id}`, workspace_id: `w-${id}`, checkout_id: id, label: "Tab 1", empty: false, delegated: false, panes: [{ ...blankPane(), id: pane, device_id: "local", device_pane_id: pane, cwd: path, engine_label: null, terminal_title: null, identity_label: null, status_code: "idle", requires_close_confirmation: false, requires_close_status_check: false }], sidebar: { focused_pane_id: "", manual_name: null, number: 0, named_by_operator: false, program: null }, agent: null }], active_tab_id: `t-${id}`, strip: [],
});
const workspace = (one: Checkout, label: string) => ({ id: one.workspace_id, label, device_id: "local", path: one.path, registered: true, temporary: false, pinned: false, inactive_checkouts: { expanded: false, checkout_ids: [] }, agent_scope: undefined as never, checkouts: [one] });
const rest = (recent: string[] = []) => ({
  navigator: { focused_device_id: "local", devices: [{ id: "local", kind: "local" }], workspaces: [workspace(checkout("app", "/work/app", "p-app"), "app"), workspace(checkout("site", "/work/site", "p-site"), "site")] },
  ui_state: { recent_places: recent.map((pane_id) => ({ kind: "pane", pane_id })) },
}) as unknown as SnapshotRest;
const startFolder = (id: string, gone = false) => ({ project: { id, name: id, gone } });

describe("the project a room's examples hand the bot", () => {
  it("is none while Hide lists no project, so the room offers the tasks that need none", () => {
    expect(exampleProject({ navigator: { workspaces: [] }, ui_state: {} } as unknown as SnapshotRest, null)).toBeNull();
  });

  it("is the bot's start folder, then the project the operator was in last, then the first project", () => {
    expect(exampleProject(rest(["p-app"]), startFolder("w-site"))).toEqual({ kind: "project", id: "/work/site", name: "site" });
    expect(exampleProject(rest(["p-site"]), startFolder("w-site", true))).toEqual({ kind: "project", id: "/work/site", name: "site" });
    expect(exampleProject(rest(["p-gone", "p-site"]), null)).toEqual({ kind: "project", id: "/work/site", name: "site" });
    expect(exampleProject(rest(), startFolder("w-gone"))).toEqual({ kind: "project", id: "/work/app", name: "app" });
  });

  it("leads the post with the project's chip, and posts the words alone with none", () => {
    const project = { kind: "project" as const, id: "/work/app", name: "app" };
    expect(examplePost("Show me what this project does", project)).toEqual({ text: "@project(/work/app app) Show me what this project does", mentions: [project] });
    expect(examplePost("What can I hand to you?", null)).toEqual({ text: "What can I hand to you?", mentions: [] });
  });
});
