import { describe, expect, it } from "vitest";
import { answerView } from "./missionAnswer";
import { turnItems } from "./missions";
import type { Mission, MissionNode } from "./snapshot";
import { threadMissions, threadMissionView } from "./threadMission";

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

describe("the missions a thread shows", () => {
  it("puts in its slot the mission the core says asked first, not the newest that holds a decision", () => {
    // Review R1: A asked first, B later; the core's choice (`asking_missions`) is A, which its 내 차례 line names too.
    const a = asking("mission-1");
    const b = asking("mission-2");
    expect(threadMissions(["mission-1", "mission-2"], ["mission-1", "mission-2"], [a, b]).slot?.id).toBe("mission-1");
    // B answered and its asks empty while its decision still stands: B no longer asks, so it is not chosen over A.
    const answered = { ...b, asks: [], answer: { key: 3, text: "x", option: 1, state: "waiting" as const } };
    expect(threadMissions(["mission-1"], ["mission-1", "mission-2"], [a, answered]).slot?.id).toBe("mission-1");
    // The oldest of nine asks and the row's chips keep the newest eight: the slot still holds it.
    const nine = Array.from({ length: 9 }, (_, index) => mission(`mission-${index + 1}`));
    const oldest = { ...asking("mission-1") };
    expect(threadMissions(["mission-1"], nine.map((one) => one.id), [oldest, ...nine.slice(1)]).slot?.id).toBe("mission-1");
  });

  it("holds the newest open mission when none asks, and none the store does not hold", () => {
    const quiet = mission("mission-1");
    expect(threadMissions([], ["mission-9", "mission-1"], [quiet]).slot?.id).toBe("mission-1");
    expect(threadMissions(["mission-9"], ["mission-9"], [quiet])).toEqual({ slot: null, ended: [] });
    expect(threadMissions(["mission-1"], ["mission-1"], null)).toEqual({ slot: null, ended: [] });
  });

  it("keeps every finished mission's end whatever the slot holds, oldest first", () => {
    // Review R3: A finished, B runs: B takes the slot and A still leaves its completion card.
    const first = mission("mission-1", { status: "done", closed_at_unix_ms: 5 });
    const second = mission("mission-2", { status: "cancelled", closed_at_unix_ms: 9 });
    const running = mission("mission-3");
    const held = threadMissions([], ["mission-1", "mission-2", "mission-3"], [first, second, running]);
    expect(held.slot?.id).toBe("mission-3");
    expect(held.ended.map((one) => one.id)).toEqual(["mission-1", "mission-2"]);
    // Review round 1, R3: one finished and eight open, past the head's eight chips: the finished one keeps its card.
    const open = Array.from({ length: 8 }, (_, index) => mission(`mission-${index + 2}`));
    const many = threadMissions([], ["mission-1", ...open.map((one) => one.id)], [first, ...open]);
    expect(many.ended.map((one) => one.id)).toEqual(["mission-1"]);
    expect(many.slot?.id).toBe("mission-9");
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

    // Kept by the core while it waits for the Conductor's turn.
    const kept = view({ ...one, answer: { key: 3, text: "Files an agent opened", option: 1, state: "waiting" } });
    expect([kept.decision, kept.answered?.sent?.state]).toEqual([null, "waiting"]);
    // Delivered, the mission settles the question and forgets the answer (`settle_answered`, verify round 1 F1): the
    // thread's own record of it stands, alone.
    const delivered = { ...one, decision: null, question: null, asks: [], answer: null };
    const recorded = { text: "Files an agent opened" };
    expect(threadMissionView(delivered, answerView(delivered, null, null), [], recorded).answered).toEqual({ text: "Files an agent opened", sent: null });
    expect(view(delivered).answered).toBeNull();
    // A newer question waiting on the operator puts the old answer away until it is answered.
    expect(threadMissionView(one, answerView(one, null, null), [], recorded).answered).toBeNull();
  });

  it("puts every other thing the mission asks of the operator on the card, not what it only shows", () => {
    const gate = node("ui", { status: "working", attention: { to: "operator", reason: "human_gate", since_unix_ms: 5 } as MissionNode["attention"] });
    const one = mission("mission-140", { nodes: [gate], asks: [{ kind: "attention", node: "ui", since_unix_ms: 5 }] });
    const drawn = view(one);
    expect(drawn.decision).toBeNull();
    expect(drawn.others.map((item) => item.kind)).toEqual(["attention"]);
    // Review R2: no Conductor and no raise held: the map draws it on its Conductor row, which the thread has not.
    const lost = mission("mission-140", { conductor: { ...one.conductor, present: false }, asks: [{ kind: "takeover", since_unix_ms: 5 }] });
    expect(view(lost).others.map((item) => item.kind)).toEqual(["takeover"]);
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
