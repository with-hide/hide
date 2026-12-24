import { describe, expect, it } from "vitest";
import { deviceMissions, groupMissions, listedMissions, missionEntry, missionPillKey, missionProjectLabel, missionProjects, rowLine, rowLineText } from "./missionList";
import type { Notices } from "./notices";
import { workerEscalation } from "./missions";
import { missionHome } from "./devices";
import type { AgentRow, Device, Mission, MissionNode } from "./snapshot";
import { notice } from "../test/notices";
import { blankMission, blankMissionNode } from "./blankRows";

// The mission screen's table (PRD mission-screen D-06, B1, B3-B5, B10, B11;
// PRD mission-tool B5, B7): which missions a device lists, its project chips,
// the group each stands in, the sidebar row's number and the list's order.

function node(key: string, extra: Partial<MissionNode> = {}): MissionNode {
  return { ...blankMissionNode(), key, title: key, kind: "change", depends_on: [], status: "planned", blocked: null, delivery: "pr", worker: null, agent_id: null, pane_id: null, machine: null, pr: null, base_pr: null, branch: null, pr_state: null, pr_url: null, stage: null, attempts: 0, line: null, change: null, review: null, criteria: [], criteria_met: 0, criteria_skipped: 0, steps: [], brief_bytes: null, external: null, unread: false, reopened: 0, started_at_unix_ms: null, finished_at_unix_ms: null, commit: null, landing: null, verdict: null, checks: null, attention: null, hide: null, ...extra, prs: extra.prs ?? (extra.pr != null ? [{ number: extra.pr, state: extra.pr_state ?? null, url: extra.pr_url ?? null, repo: "", reference: null }] : []) };
}

function mission(id: string, extra: Partial<Mission> = {}): Mission {
  return { ...blankMission(), id, title: `Mission ${id}`, workspace_id: "w", project: "/repo", checkout_path: "/repo", device_id: "mac", status: "running", scope: "pr", cap: 4, exempt: false, strength: null, conductor: { pane_id: "p1", name: "conductor", agent_kind: "claude", session: null, present: true, takes_answers: true }, nodes: [], merge_order: [], landing_order: [], stack_waiting: 0, check: null, github: null, decision: null, question: null, answer: null, answer_failed: null, delay: null, report: null, created_at_unix_ms: 1, started_at_unix_ms: 1, closed_at_unix_ms: null, running: 0, stale: false, github_stale: false, github_read_at_unix_ms: null, ...extra };
}

const noRows = () => null;
/** Every device lists its own missions. */
const own = (deviceId: string) => deviceId;
/** The core's notice list holding the missions `ids` ask of the operator, and nothing else. */
const listing = (...ids: string[]): Notices => ({
  items: ids.map((id) => notice("mission_ask", { kind: "mission", device: "local", id }, "needs_you")),
  tiles: [],
});
const entryOf = (m: Mission, listed: boolean, rows: (node: MissionNode) => AgentRow | null = noRows) => missionEntry(m, (n) => workerEscalation(rows(n)), listed ? listing(m.id) : listing());
const group = (m: Mission, rows: (node: MissionNode) => AgentRow | null = noRows) => entryOf(m, false, rows).group;
/** How many items the row of a mission the list holds leads with as the operator's: what awaits them, never what waits on the Conductor. */
const turns = (m: Mission, rows: (node: MissionNode) => AgentRow | null = noRows) => entryOf(m, true, rows).turn.length;

describe("the missions a device lists (D-06, B3)", () => {
  it("keeps the bot name on a mission without offering its folder as a project", () => {
    const report = mission("report", { workspace_id: "folder", project: "/desk/bots/b3", bot_folder_name: "Reports" });
    const catalog = [{ id: "folder", label: "b3" }];
    expect(missionProjects([report, mission("other")], catalog)).toEqual([{ id: "w", label: "repo" }]);
    expect(missionProjectLabel(report, catalog)).toBe("Reports");
    expect(missionProjectLabel(report, [])).toBe("Reports");
  });

  it("takes every project's missions of the device and none of another device's", () => {
    const missions = [mission("a"), mission("b", { workspace_id: "w2", project: "/other" }), mission("c", { device_id: "mini" })];
    expect(deviceMissions(missions, "mac", own).map((m) => m.id)).toEqual(["a", "b"]);
    expect(deviceMissions(missions, "mini", own).map((m) => m.id)).toEqual(["c"]);
    expect(deviceMissions(missions, "gone", own)).toEqual([]);
  });

  it("takes the missions of a device reached over SSH alone, which has no mission screen of its own", () => {
    const missions = [mission("a"), mission("away", { device_id: "build-box" }), mission("server", { device_id: "mini" })];
    const devices = [
      { id: "mac", kind: "local" },
      { id: "build-box", kind: "remote", ssh_alias: "build-box" },
      { id: "mini", kind: "remote", ssh_alias: "mini", peer_key: "k" },
    ] as unknown as Device[];
    const home = (id: string) => missionHome(devices, id);
    expect(deviceMissions(missions, "mac", home).map((m) => m.id)).toEqual(["a", "away"]);
    expect(deviceMissions(missions, "build-box", home)).toEqual([]);
    expect(deviceMissions(missions, "mini", home).map((m) => m.id)).toEqual(["server"]);
  });

  it("offers each project once as a chip, by its catalog name or else its folder's", () => {
    const missions = [mission("a"), mission("b", { workspace_id: "w2", project: "/work/atorni-ax" }), mission("c")];
    expect(missionProjects(missions, [{ id: "w", label: "herdr-ide" }])).toEqual([{ id: "w2", label: "atorni-ax" }, { id: "w", label: "herdr-ide" }]);
    expect(missionProjects([mission("d", { workspace_id: "w3", project: "C:\\work\\billing" })], [])).toEqual([{ id: "w3", label: "billing" }]);
  });
});

describe("the group a mission stands in (B5) and the rail's number (D-08)", () => {
  it("leads a mission the list holds with what awaits the operator, whatever its state", () => {
    expect(entryOf(mission("m", { decision: "Which order?" }), true).group).toBe("turn");
    expect(turns(mission("m", { decision: "Which order?" }))).toBe(1);
    expect(turns(mission("m", { conductor: { pane_id: "p1", name: "c", agent_kind: "claude", session: null, present: false, takes_answers: true } }))).toBe(1);
    expect(turns(mission("m", { nodes: [node("x", { kind: "wait", status: "working", attention: { reason: "pr_closed", pr: 3, to: "operator", since_unix_ms: 1, choices: ["leave", "drop"], unmet_nodes: 0 } })] }))).toBe(1);
    // What waits on the Conductor is not the operator's yet.
    expect(turns(mission("m", { nodes: [node("x", { status: "working", attention: { reason: "worker_ended", pr: null, to: "conductor", since_unix_ms: 1, choices: ["leave", "drop"], unmet_nodes: 0 } })] }))).toBe(0);
    expect(turns(mission("m", { status: "merge_wait", nodes: [node("x", { status: "done", pr: 3, pr_state: "mergeable", landing: { state: "left", action: "merge" } })], landing_order: ["x"] }))).toBe(1);
    const raised = { escalation: { cause: "draft" } } as unknown as AgentRow;
    expect(turns(mission("m", { nodes: [node("x", { status: "working", pane_id: "p9" })] }), (n) => (n.pane_id === "p9" ? raised : null))).toBe(1);
  });

  it("puts a plan or a running mission with nothing for the operator in 진행 중, a quiet merge wait in 머지 기다림, and a closed one in 끝남", () => {
    expect(group(mission("m", { status: "planning" }))).toBe("running");
    expect(group(mission("m", { nodes: [node("x", { status: "working" })] }))).toBe("running");
    expect(group(mission("m", { status: "merge_wait", nodes: [node("x", { status: "done", pr: 3, pr_state: "merged", landing: { state: "landed", proof: { by: "merged" } } })] }))).toBe("merge_wait");
    expect(group(mission("m", { status: "done", decision: "left over" }))).toBe("closed");
    expect(group(mission("m", { status: "cancelled" }))).toBe("closed");
  });
});

describe("the group a mission stands in, from the core's asks (mission-126 A1)", () => {
  // The same merge wait the older rule above counts as the operator's: the core that sends its asks judges it, so the list agrees with
  // the sidebar, the device's Needs You number and the notices.
  const waiting = { status: "merge_wait" as const, nodes: [node("x", { status: "done", pr: 3, pr_state: "mergeable", landing: { state: "left", action: "merge" } })], landing_order: ["x"] };

  it("puts a merge wait whose core asks nothing in 머지 기다림, still drawing what is left to merge, and counts it nowhere", () => {
    const entry = missionEntry(mission("m", { ...waiting, asks: [] }), () => null, listing());
    expect([entry.group, entry.turn.length, entry.lead?.kind]).toEqual(["merge_wait", 0, "landing"]);
  });

  it("puts a merge the core asks of the operator in 내 차례 and counts it once", () => {
    const entry = missionEntry(mission("m", { ...waiting, asks: [{ kind: "merge", nodes: ["x"], since_unix_ms: 5 }] }), () => null, listing("m"));
    expect([entry.group, entry.turn.length, entry.lead?.kind]).toEqual(["turn", 1, "landing"]);
  });

  it("puts a running mission whose core asks nothing in 진행 중 even with a decision it no longer asks", () => {
    expect(group(mission("m", { decision: "Which order?", asks: [] }))).toBe("running");
    expect(entryOf(mission("m", { decision: "Which order?", asks: [{ kind: "decision", since_unix_ms: 1 }] }), true).group).toBe("turn");
  });
});

describe("the list's order (B5, B7)", () => {
  it("draws only groups that hold a mission, top down, open ones newest first and closed ones by when they closed", () => {
    const entries = [
      mission("old-run", { created_at_unix_ms: 1 }),
      mission("new-run", { created_at_unix_ms: 5 }),
      mission("closed-first", { status: "done", closed_at_unix_ms: 10 }),
      mission("closed-last", { status: "cancelled", closed_at_unix_ms: 30 }),
      mission("ask", { decision: "?" }),
    ].map((m) => missionEntry(m, () => null, listing("ask")));
    expect(groupMissions(entries).map(({ group: name, entries: rows }) => [name, rows.map((row) => row.mission.id)])).toEqual([
      ["turn", ["ask"]],
      ["running", ["new-run", "old-run"]],
      ["closed", ["closed-last", "closed-first"]],
    ]);
  });
});

describe("the list beside the detail (B10, B11)", () => {
  it("walks the groups top down, 끝남 cut to its newest three until 모두 ›", () => {
    const closed = (id: string, at: number) => mission(id, { status: "done", closed_at_unix_ms: at });
    const entries = [mission("run"), mission("ask", { decision: "Which?" }), closed("c1", 10), closed("c2", 40), closed("c3", 30), closed("c4", 20)].map((m) => missionEntry(m, noRows, listing("ask")));
    const groups = groupMissions(entries);
    expect(listedMissions(groups, false).map((entry) => entry.mission.id)).toEqual(["ask", "run", "c2", "c3", "c4"]);
    expect(listedMissions(groups, true).map((entry) => entry.mission.id)).toEqual(["ask", "run", "c2", "c3", "c4", "c1"]);
  });
});

describe("a mission whose Conductor has not got its letters (hide-private issue 678)", () => {
  it("stands in 내 차례 with the count and what to do, and leaves it once they are delivered", async () => {
    const { initializeInterfaceI18n } = await import("./i18n/instance");
    const t = initializeInterfaceI18n("en").getFixedT(null, "translation");
    const held = mission("a", { conductor_letters: { count: 4, reason: "draft", since_unix_ms: 1 } });
    const entry = missionEntry(held, () => null, listing("a"));
    expect(entry.group).toBe("turn");
    expect(missionPillKey(held, entry.turn[0] ?? null)).toBe("missionScreen.pill.letters");
    expect(rowLineText(rowLine(held, entry.turn[0] ?? null)!, t)).toBe("Letters waiting for the Conductor: 4 · unsent text in the Conductor's input: send or clear it");
    expect(group(mission("a", { conductor_letters: null }))).toBe("running");
    // Hide's notice alone is not a letter to read: its pill names the notice (B2 review, finding 8).
    const notices = mission("a", { conductor_letters: { count: 0, notices: 1, reason: "draft", since_unix_ms: 1 } });
    const noticeEntry = missionEntry(notices, () => null, listing("a"));
    expect(missionPillKey(notices, noticeEntry.turn[0] ?? null)).toBe("missionScreen.pill.notices");
    expect(t(missionPillKey(notices, noticeEntry.turn[0] ?? null))).toBe("Deliver notice");
    const mixed = mission("a", { conductor_letters: { count: 2, notices: 1, reason: "draft", since_unix_ms: 1 } });
    expect(missionPillKey(mixed, missionEntry(mixed, () => null, listing("a")).turn[0] ?? null)).toBe("missionScreen.pill.letters");
  });
});

describe("the turn pill words the operator's action (B6)", () => {
  it("names the action in every language, and says 지휘 다시 열기 for a mission no Conductor holds", async () => {
    const { initializeInterfaceI18n } = await import("./i18n/instance");
    const asked = mission("a", { decision: "?" });
    const word = (language: "en" | "ko" | "zh-CN" | "ja", turn: Parameters<typeof missionPillKey>[1]) => initializeInterfaceI18n(language).getFixedT(null, "translation")(missionPillKey(asked, turn));
    const turns = [{ kind: "decision" }, { kind: "landing" }, { kind: "landing", git: true }, { kind: "worker_blocked" }, { kind: "human_turn" }, { kind: "letters" }, { kind: "attention" }, { kind: "takeover" }] as const;
    const words = (language: "en" | "ko" | "zh-CN" | "ja") => turns.map((turn) => word(language, turn));
    expect(words("ko")).toEqual(["답하기", "머지하기", "합치기", "막힌 곳 보기", "확인하기", "편지 읽기", "확인하기", "지휘 다시 열기"]);
    expect(words("en")).toEqual(["Answer", "Merge", "Join", "See what's stuck", "Take a look", "Read letters", "Take a look", "Resume command"]);
    expect(words("zh-CN")).toEqual(["去回答", "去合并", "去汇合", "查看受阻处", "去查看", "读信件", "去查看", "重新开启指挥"]);
    expect(words("ja")).toEqual(["答える", "マージする", "合流する", "停止箇所を見る", "確認する", "手紙を読む", "確認する", "指揮を再開"]);
    expect(missionPillKey(mission("b", {}), null)).toBe("mission.pill.running");
    initializeInterfaceI18n("en");
  });
});

// mission-135 desktop: whether a mission stands in 내 차례 is the core's notice list, the one the sidebar's 내 차례
// draws, so a finished mission that still asks stands there (notice map hole 2) and a put-away one does not (hole 3).
describe("the desktop's group, from the core's notice list", () => {
  const asks: Mission["asks"] = [{ kind: "attention", node: "x", since_unix_ms: 5 }];
  const raised = node("x", { status: "working", attention: { reason: "conductor_failed", pr: null, to: "operator", since_unix_ms: 5, choices: ["leave", "drop"], unmet_nodes: 0 } });

  it("stands a finished mission the list holds in 내 차례, leading with what it still asks", () => {
    const entry = missionEntry(mission("m", { status: "done", closed_at_unix_ms: 9, nodes: [raised], asks }), () => null, listing("m"));
    expect([entry.group, entry.turn.map((item) => item.kind), entry.lead?.kind]).toEqual(["turn", ["attention"], "attention"]);
  });

  it("leaves a mission the list does not hold, put away, out of 내 차례 with no ask on its row", () => {
    const running = missionEntry(mission("m", { nodes: [raised], asks }), () => null, listing());
    expect([running.group, running.turn, running.lead]).toEqual(["running", [], null]);
    const finished = missionEntry(mission("m", { status: "done", closed_at_unix_ms: 9, nodes: [raised], asks }), () => null, listing());
    expect([finished.group, finished.turn, finished.lead]).toEqual(["closed", [], null]);
  });

  it("keeps an answered decision on a row the list does not hold, saying it is on its way", () => {
    const answered = mission("m", { decision: "Which?", question: { key: 1, node: null }, answer: { key: 1, text: "A", option: null, state: "waiting" }, asks: [] } as unknown as Partial<Mission>);
    const entry = missionEntry(answered, () => null, listing());
    expect([entry.group, entry.lead?.kind]).toEqual(["running", "decision"]);
  });
});
