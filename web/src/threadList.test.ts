import { describe, expect, it } from "vitest";
import type { DeskOutput } from "./desk";
import type { Mission, MissionNode, SessionPull, ViewDisplaySnapshot } from "./snapshot";
import { listKey, threadList, type ListSession, type ThreadListInput } from "./threadList";

// A Hide Bot thread's list (operator decision 2026-12-09, thread #66; Doop IU3tK-WzHi page rDxwRPDU0I, frames 1, 4, 5;
// mission-141 decisions D-A, D-B, D-C). The expected groups are the design's, written out here, not read back from the module.

const output = (id: string, seen = false): DeskOutput => ({ id, kind: "doc", label: `${id}.md`, thumb: null, seen, pr_state: null, device_id: "mac", checkout: "/repo", path: `/repo/${id}.md`, url: null });
const line = (pane: string, extra: Partial<ListSession> = {}): ListSession => ({ pane, name: `session ${pane}`, mark: "going", read: false, words: "작업 중", ended: false, ...extra });
const pull = (number: number): SessionPull => ({ url: `https://github.com/o/r/pull/${number}`, number, title: `PR ${number}`, state: "pending", own: true, holders: [], stale: false, last_read_at_unix_ms: null });
const tab = (id: string, kind: ViewDisplaySnapshot["kind"]): ViewDisplaySnapshot => ({ id, tab_id: null, path: "", label: id, kind, committed: null, preview: false, state: "open", reason: null });

function mission(id: string, conductor: string, workers: string[] = []): Mission {
  const nodes = workers.map((pane, index) => ({ key: `n${index}`, pane_id: pane }) as MissionNode);
  return { id, title: id, workspace_id: "w", project: "/repo", checkout_path: "/repo", device_id: "mac", status: "running", scope: "pr", cap: 4, exempt: false, strength: null, conductor: { pane_id: conductor, name: "conductor", agent_kind: "claude", session: null, present: true, takes_answers: true }, nodes, merge_order: [], landing_order: [], stack_waiting: 0, check: null, github: null, decision: null, question: null, answer: null, answer_failed: null, delay: null, report: null, asks: [], created_at_unix_ms: 1, started_at_unix_ms: 1, closed_at_unix_ms: null, running: 0, stale: false, github_stale: false, github_read_at_unix_ms: null } as Mission;
}

function input(extra: Partial<ThreadListInput> = {}): ThreadListInput {
  return { outputs: [], missions: [], started: [], opened: [], lines: new Map(), cleared: new Set(), pulls: [], displays: [], ...extra };
}

const groups = (model: ReturnType<typeof threadList>) => [
  ...(model.views ? ["views"] : []),
  ...(model.missions.length ? ["missions"] : []),
  ...(model.work.length ? ["work"] : []),
  ...(model.pulls.length ? ["pulls"] : []),
  ...(model.browser.length ? ["browser"] : []),
];

describe("a thread's list", () => {
  it("draws no group that is empty, and only the groups that hold something, in their fixed order", () => {
    expect(groups(threadList(input()))).toEqual([]);
    expect(threadList(input()).count).toBe(0);
    expect(groups(threadList(input({ pulls: [pull(3)], outputs: [output("a")] })))).toEqual(["views", "pulls"]);
  });

  it("shows the first five Views in the core's order, the rest one older line, and counts every one", () => {
    // The core sends them not looked at first, then the newest (`made.rs`); the list keeps that order.
    const outputs = [output("u1"), output("u2"), output("s1", true), output("s2", true), output("s3", true), output("s4", true), output("s5", true)];
    const model = threadList(input({ outputs }));
    expect(model.views?.lines.map((one) => one.id)).toEqual(["u1", "u2", "s1", "s2", "s3"]);
    expect(model.views?.older).toBe(2);
    expect(model.views?.total).toBe(7);
    expect(model.count).toBe(7);
  });

  it("lists a mission's Conductor and the workers opened at the left under its line, and never again in 작업 (D-A, D-B)", () => {
    const lines = new Map([line("cond"), line("w1"), line("w2"), line("other"), line("mine")].map((one) => [one.pane, one]));
    const model = threadList(input({
      missions: [mission("mission-141", "cond", ["w1", "w2"])],
      // The thread started its Conductor and one session of its own; the operator opened worker w1 from the node summary, and another session.
      started: ["cond", "mine"],
      opened: ["other", "w1"],
      lines,
    }));
    expect(model.missions.map((one) => [one.mission.id, one.sessions.map((session) => session.pane)])).toEqual([["mission-141", ["cond", "w1"]]]);
    expect(model.work.map((session) => session.pane)).toEqual(["mine"]);
    // A mission line, its two sessions and the one session.
    expect(model.count).toBe(4);
  });

  it("keeps an ended session dimmed until its × clears it, and a View until its ×, which a fresh open of it undoes (D-C)", () => {
    const lines = new Map([line("done", { ended: true, mark: null, words: "끝남" }), line("live")].map((one) => [one.pane, one]));
    const seen = output("v1", true);
    expect(threadList(input({ started: ["done", "live"], lines })).work.map((one) => [one.pane, one.ended])).toEqual([["done", true], ["live", false]]);
    const cleared = new Set([listKey({ session: "done" }), listKey({ session: "live" }), listKey({ view: seen })]);
    const model = threadList(input({ started: ["done", "live"], lines, outputs: [seen, output("v2")], cleared }));
    // A running session has no close, so a key for it clears nothing.
    expect(model.work.map((one) => one.pane)).toEqual(["live"]);
    expect(model.views?.lines.map((one) => one.id)).toEqual(["v2"]);
    // An agent opening it again makes it not looked at, a new line to look at.
    expect(threadList(input({ outputs: [output("v1", false)], cleared })).views?.lines.map((one) => one.id)).toEqual(["v1"]);
  });

  it("leaves out a session whose row and card are both gone, and lists the pull requests and the desk's browser tabs, newest first", () => {
    const model = threadList(input({
      started: ["gone"],
      pulls: [pull(1), pull(2)],
      displays: [tab("file", "file"), tab("b1", "browser"), tab("card", "card"), tab("b2", "browser")],
    }));
    expect(model.work).toEqual([]);
    expect(model.pulls.map((one) => one.number)).toEqual([1, 2]);
    expect(model.browser.map((one) => one.id)).toEqual(["b2", "b1"]);
    expect(model.count).toBe(4);
  });
});
