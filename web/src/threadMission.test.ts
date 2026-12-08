import { describe, expect, it } from "vitest";
import { answerView } from "./missionAnswer";
import { turnItems } from "./missions";
import type { Mission, MissionNode } from "./snapshot";
import { threadMission, threadMissionView } from "./threadMission";

// with-hide/hide issue 3802: what a Hide Bot thread draws of the mission its
// sessions conduct, read from the mission's own record: what it asks over the
// box, the answer sent, and its end.

function node(key: string, extra: Partial<MissionNode> = {}): MissionNode {
  return { key, title: key, kind: "change", depends_on: [], status: "planned", blocked: null, delivery: "pr", worker: null, agent_id: null, pane_id: null, machine: null, pr: null, base_pr: null, branch: null, pr_state: null, pr_url: null, stage: null, attempts: 0, line: null, change: null, review: null, criteria: [], criteria_met: 0, criteria_skipped: 0, steps: [], brief_bytes: null, external: null, unread: false, reopened: 0, started_at_unix_ms: null, finished_at_unix_ms: null, commit: null, landing: null, verdict: null, checks: null, attention: null, hide: null, ...extra, prs: extra.prs ?? (extra.pr != null ? [{ number: extra.pr, state: extra.pr_state ?? null, url: null }] : []) };
}

function mission(id: string, extra: Partial<Mission> = {}): Mission {
  return { id, title: `Mission ${id}`, workspace_id: "w", project: "/repo", checkout_path: "/repo", device_id: "mac", status: "running", scope: "pr", cap: 4, exempt: false, strength: null, conductor: { pane_id: "p1", name: "conductor", agent_kind: "claude", session: null, present: true, takes_answers: true }, nodes: [], merge_order: [], landing_order: [], stack_waiting: 0, check: null, github: null, decision: null, question: null, answer: null, answer_failed: null, delay: null, report: null, asks: [], created_at_unix_ms: 1, started_at_unix_ms: 1, closed_at_unix_ms: null, running: 0, stale: false, github_stale: false, github_read_at_unix_ms: null, ...extra };
}

const asking = (id: string) => mission(id, {
  decision: "How far may it show outside files?",
  question: { key: 3, why: null, options: ["Files an agent opened", "The same folder"], recommend: 1, node: null, asked_at_unix_ms: 10 },
  asks: [{ kind: "decision", since_unix_ms: 10 }],
});

const view = (one: Mission, pressed: Parameters<typeof answerView>[2] = null) => threadMissionView(one, answerView(one, null, pressed), turnItems(one, () => null));

describe("the mission a thread shows", () => {
  it("is the first of the thread's missions that asks, else its first, and none the store does not hold", () => {
    const quiet = mission("mission-1");
    expect(threadMission(["mission-1", "mission-2"], [quiet, asking("mission-2")])?.id).toBe("mission-2");
    expect(threadMission(["mission-1", "mission-9"], [quiet])?.id).toBe("mission-1");
    expect(threadMission(["mission-9"], [quiet])).toBeNull();
    expect(threadMission(["mission-1"], null)).toBeNull();
  });
});

describe("what the thread draws of it", () => {
  it("asks its decision with the choices and the recommendation until a choice is pressed, then shows the answer as the operator's", () => {
    const one = asking("mission-140");
    const open = view(one);
    expect(open.decision?.options).toEqual(["Files an agent opened", "The same folder"]);
    expect(open.decision?.recommend).toBe(1);
    expect(open.answered).toBeNull();

    // Pressed: the card goes and the answer stands at once, before the core keeps it.
    const pressed = view(one, { key: 3, text: "Files an agent opened", failed: null, resend: false });
    expect(pressed.decision).toBeNull();
    expect(pressed.answered?.text).toBe("Files an agent opened");
    expect(pressed.answered?.sent?.state).toBe("sending");

    // Kept by the core, then taken down by the Conductor: the answer stays, settled.
    const kept = view({ ...one, answer: { key: 3, text: "Files an agent opened", option: 1, state: "waiting" } });
    expect([kept.decision, kept.answered?.sent?.state]).toEqual([null, "waiting"]);
    const settled = view({ ...one, decision: null, question: null, asks: [], answer: { key: 3, text: "Files an agent opened", option: 1, state: "waiting" } });
    expect(settled.answered).toEqual({ text: "Files an agent opened", sent: null });
  });

  it("puts every other thing the mission asks of the operator on the card, not what it only shows", () => {
    const gate = node("ui", { status: "working", attention: { to: "operator", reason: "human_gate", since_unix_ms: 5 } as MissionNode["attention"] });
    const one = mission("mission-140", { nodes: [gate], asks: [{ kind: "attention", node: "ui", since_unix_ms: 5 }] });
    const drawn = view(one);
    expect(drawn.decision).toBeNull();
    expect(drawn.others.map((item) => item.kind)).toEqual(["attention"]);
    // A merge wait's order to merge is the mission's state, drawn on the map, never the operator's turn.
    const waiting = mission("mission-140", { status: "merge_wait", nodes: [node("a", { status: "done", pr: 7, pr_state: "mergeable", landing: { state: "left", action: "merge" } })], landing_order: ["a"], asks: [] });
    expect(view(waiting).others).toEqual([]);
  });

  it("ends with its count and the pull requests still waiting to merge", () => {
    const done = mission("mission-140", {
      status: "done",
      nodes: [node("a", { status: "done", pr: 1, pr_state: "merged" }), node("b", { status: "done", pr: 2, pr_state: "mergeable" }), node("c", { status: "dropped" })],
    });
    expect(view(done).ended).toEqual({ status: "done", done: 2, total: 2, waiting: 1 });
    expect(view(mission("mission-140")).ended).toBeNull();
  });
});
