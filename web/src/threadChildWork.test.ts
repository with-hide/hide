import { describe, expect, it } from "vitest";
import { initializeInterfaceI18n } from "./i18n/instance";
import type { DeskThreadAsk, DeskThreadChildSession, Mission, MissionNode } from "./snapshot";
import { lineRetries, rowWords } from "./talkLines";
import type { DeskThreadRow } from "./snapshot";
import { childHold, childMissionLine, childProgress, childSessionsLine } from "./threadChildWork";
import { blankMission, blankMissionNode } from "./blankRows";

// Operator decision 2026-12-10 (child-working-9 B): what the lines under a bot thread's reply bar read of its missions
// and sessions at work, and what holds still because it waits on the operator.

const t = initializeInterfaceI18n("en").getFixedT(null, "translation");

function node(key: string, extra: Partial<MissionNode> = {}): MissionNode {
  return { ...blankMissionNode(), key, title: key, kind: "change", depends_on: [], status: "planned", blocked: null, delivery: "pr", worker: null, agent_id: null, pane_id: null, machine: null, pr: null, base_pr: null, branch: null, pr_state: null, pr_url: null, stage: null, attempts: 0, line: null, change: null, review: null, criteria: [], criteria_met: 0, criteria_skipped: 0, steps: [], brief_bytes: null, external: null, unread: false, reopened: 0, started_at_unix_ms: null, finished_at_unix_ms: null, commit: null, landing: null, verdict: null, checks: null, attention: null, hide: null, prs: [], ...extra };
}

function mission(extra: Partial<Mission> = {}): Mission {
  return { ...blankMission(), id: "mission-1", title: "Reply bar", workspace_id: "w", project: "/repo", checkout_path: "/repo", device_id: "mac", status: "running", scope: "pr", cap: 4, exempt: false, strength: null, conductor: { pane_id: "p1", name: "conductor", agent_kind: "claude", session: null, present: true, takes_answers: true }, nodes: [], merge_order: [], landing_order: [], stack_waiting: 0, check: null, github: null, decision: null, question: null, answer: null, answer_failed: null, delay: null, report: null, asks: [], created_at_unix_ms: 1, started_at_unix_ms: 1, closed_at_unix_ms: null, running: 0, stale: false, github_stale: false, github_read_at_unix_ms: null, ...extra };
}

const NODES = [node("spec", { status: "done" }), node("api", { title: "API", status: "working" }), node("ui", { title: "Screen", status: "working" }), node("docs")];

function session(job: string, extra: Partial<DeskThreadChildSession> = {}): DeskThreadChildSession {
  return { job, pane_id: `w1:${job}`, title: job, agent_kind: "claude", mark: "going", started_at_unix_ms: 1, ...extra };
}

describe("a bot thread's mission line", () => {
  it("moves while steps are at work, naming the first and counting the rest, its bar done then at work", () => {
    const running = mission({ nodes: NODES });
    expect(childMissionLine(running, false, t)).toEqual({ state: "work", moving: true, words: "API", more: 1 });
    expect(childProgress(running, "work")).toEqual({ done: 1, working: 2, total: 4 });
  });

  it("holds still once the operator stopped it, saying so, and names no step at work until it goes on", () => {
    const rest = (one: MissionNode) => (one.status === "working" ? { ...one, work: { state: "stopped" as const, cause: null, since_unix_ms: 1 } } : one);
    const stopped = mission({ nodes: NODES.map(rest), halt: { key: 9, since_unix_ms: 1, stage: { at: "stopped" }, moving: [] } });
    expect(childMissionLine(stopped, false, t)).toEqual({ state: "work", moving: false, words: "Stopped by you", more: 0 });
    expect(childProgress(stopped, "work")).toEqual({ done: 1, working: 0, total: 4 });
  });

  it("holds still on the operator's to-do while it waits on them, the decision's words", () => {
    const asking = mission({ nodes: NODES, decision: "Pick a draft", asks: [{ kind: "decision", since_unix_ms: 1 }] });
    expect(childMissionLine(asking, true, t)).toEqual({ state: "turn", moving: false, words: "Pick a draft", more: 0 });
    // Not among the row's asking missions, it is read as running.
    expect(childMissionLine(asking, false, t).state).toBe("work");
  });

  it("holds still on 머지 대기 with its bar full once only its merges wait, and on 계획 중 before its first plan", () => {
    const merging = mission({ status: "merge_wait", nodes: NODES.map((one) => ({ ...one, status: one.key === "docs" ? ("planned" as const) : ("done" as const) })) });
    expect(childMissionLine(merging, false, t)).toEqual({ state: "merge", moving: false, words: t("mission.pane.mergeWait"), more: 0 });
    expect(childProgress(merging, "merge")).toEqual({ done: 4, working: 0, total: 4 });
    expect(childMissionLine(mission({ status: "planning" }), false, t)).toEqual({ state: "plan", moving: false, words: t("mission.pane.planning"), more: 0 });
  });
});

describe("a bot thread's sessions line", () => {
  it("names the core's first session, stacks at most three logos and leaves the rest to 외 n개", () => {
    const line = childSessionsLine([session("a"), session("b", { agent_kind: "codex" }), session("c", { agent_kind: "grok" }), session("d")]);
    expect(line?.named.job).toBe("a");
    expect(line?.logos).toEqual(["claude", "codex", "grok"]);
    expect(line?.rest.map((one) => one.job)).toEqual(["b", "c", "d"]);
    expect(childSessionsLine([])).toBeNull();
  });

  it("says what a session waits on the operator for, and nothing while it works", () => {
    expect(t(childHold(session("a", { ask: "approval" }))!)).toBe("Waiting for approval");
    expect(t(childHold(session("a", { ask: "blocked" }))!)).toBe("Blocked");
    expect(childHold(session("a"))).toBeNull();
  });
});

// Contract B19 (drawing 01) and operator 2026-12-22: where a thread has one line for it, that line says what its work does
// in place of what its bot does, never of what the operator acts on.
describe("a thread's one line while its missions or sessions work", () => {
  const row = (extra: Partial<DeskThreadRow>) => ({ number: 1, title: "t", agent: "claude", state: "working", mark: "waiting", mark_read: false, blocked: null, wait: null, unread: false, preview: { kind: "text", text: "Handed it on" }, summary: null, ...extra }) as DeskThreadRow;
  const say = (one: DeskThreadRow, held: Mission | null = null, resting: DeskThreadAsk | null = null) => rowWords(one, { ask: null, resting, live: null, agent: "Claude Code", jobs: {}, mission: held }, t);
  const read = (ask: DeskThreadAsk["ask"]): DeskThreadAsk => ({ id: "desk:1:2", thread: 1, title: "t", since_unix_ms: 1, ask, bot: "hide", menu: { replies: 0, unread: false, running: 0 } });

  it("is the mission's steps and what it does now, before its sessions", () => {
    const work = { missions: ["mission-1"], sessions: [session("a")] };
    expect(say(row({ child_work: work }), mission({ nodes: NODES }))).toMatchObject({ tone: "quiet", text: "Mission 1/4 · API 1 more", turn: null });
  });

  it("is the first session, what it waits for and how many more", () => {
    expect(say(row({ child_work: { sessions: [session("Screen", { ask: "approval" }), session("Tests"), session("Docs")] } })).text).toBe(`Screen · ${t("desk.list.child.hold.approval")} 2 more`);
  });

  it("is its bot's turn or its reply only once nothing works, a mission the window holds no record of included", () => {
    expect(say(row({ state: "done" })).text).toBe("Handed it on");
    const turn = { phase: "thinking", line: "Reading the diff" };
    const thinking = { state: "thinking", working_line: "Reading the diff" } as const;
    expect(say(row(thinking))).toMatchObject({ text: null, turn });
    expect(say(row({ ...thinking, child_work: { missions: ["gone"] } }))).toMatchObject({ text: null, turn });
    // Its time stays the turn's.
    expect(say(row({ ...thinking, child_work: { sessions: [session("a")] } }))).toMatchObject({ text: "a", turn });
  });

  it("stays what the operator acts on while its work runs", () => {
    const child_work = { sessions: [session("a")] };
    expect(say(row({ mark: "done", unread: true, child_work }))).toMatchObject({ tone: "read", text: "Handed it on" });
    expect(say(row({ state: "stopped", child_work }))).toMatchObject({ tone: "stop" });
    expect(say(row({ state: "stopped", blocked: "signed_out", child_work }))).toMatchObject({ tone: "ask" });
    expect(say(row({ state: "waiting", wait: 2, child_work }))).toMatchObject({ text: null, turn: { phase: "waiting", place: 2 } });
    expect(say(row({ state: "asking", child_work }), null, read({ kind: "question", line: "Which one?" })).text).toBe("Which one?");
    // A session's own question too, once read: the one line may be its mission's, which says nothing of the session.
    expect(say(row({ state: "asking", child_work: { sessions: [session("a", { ask: "question" })] } }), null, read({ kind: "session", pane_id: "w1:a", name: "a", asks: "question", line: "Which one?" })).text).toContain("Which one?");
  });

  it("says no failure and offers no retry on a thread whose mission the operator stopped", () => {
    const rest = (one: MissionNode) => (one.status === "working" ? { ...one, work: { state: "stopped" as const, cause: null, since_unix_ms: 1 } } : one);
    const stopped = mission({ nodes: NODES.map(rest), halt: { key: 9, since_unix_ms: 1, stage: { at: "stopped" }, moving: [] } });
    const held = row({ state: "stopped", stop_settled: true, mark: "quiet", child_work: { missions: ["mission-1"] } });
    expect(say(held, stopped).text).not.toBe(t("desk.notice.turn_failed"));
    expect(lineRetries(held, 2)).toBe(false);
  });
});
