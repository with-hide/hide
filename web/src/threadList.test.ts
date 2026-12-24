import { describe, expect, it } from "vitest";
import type { DeskOutput } from "./desk";
import type { DetailItem, Mission, MissionNode, SessionPull, ViewDisplaySnapshot } from "./snapshot";
import { listKey, pickKey, shownLine, staleListKeys, threadList, urgentSessions, type ListSession, type ThreadListInput } from "./threadList";
import { blankMission } from "./blankRows";

// A Hide Bot thread's list (operator decision 2026-12-09, thread #66; Doop IU3tK-WzHi page rDxwRPDU0I, frames 1, 4, 5;
// mission-141 decisions D-A, D-B, D-C). The expected groups are the design's, written out here, not read back from the module.

const output = (id: string, seen = false): DeskOutput => ({ id, kind: "doc", label: `${id}.md`, thumb: null, seen, pr_state: null, device_id: "mac", checkout: "/repo", path: `/repo/${id}.md`, url: null });
const line = (pane: string, extra: Partial<ListSession> = {}): ListSession => ({ pane, name: `session ${pane}`, mark: "going", read: false, words: "작업 중", ended: false, agent: "claude", rank: 2, ...extra });
const pull = (number: number): SessionPull => ({ url: `https://github.com/o/r/pull/${number}`, number, title: `PR ${number}`, state: "pending", own: true, holders: [], stale: false, last_read_at_unix_ms: null, reference: null });
const tab = (id: string, kind: ViewDisplaySnapshot["kind"], path = ""): ViewDisplaySnapshot => ({ id, tab_id: null, path, label: id, kind, committed: null, preview: false, state: "open", reason: null, ...(kind === "file" ? { origin: { device_id: "mac", path: "/repo" } } : {}) });

function mission(id: string, conductor: string, workers: string[] = []): Mission {
  const nodes = workers.map((pane, index) => ({ key: `n${index}`, pane_id: pane }) as MissionNode);
  return { ...blankMission(), id, title: id, workspace_id: "w", project: "/repo", checkout_path: "/repo", device_id: "mac", status: "running", scope: "pr", cap: 4, exempt: false, strength: null, conductor: { pane_id: conductor, name: "conductor", agent_kind: "claude", session: null, present: true, takes_answers: true }, nodes, merge_order: [], landing_order: [], stack_waiting: 0, check: null, github: null, decision: null, question: null, answer: null, answer_failed: null, delay: null, report: null, asks: [], created_at_unix_ms: 1, started_at_unix_ms: 1, closed_at_unix_ms: null, running: 0, stale: false, github_stale: false, github_read_at_unix_ms: null } as Mission;
}

function input(extra: Partial<ThreadListInput> = {}): ThreadListInput {
  return { outputs: [], more: false, stamps: new Map(), missions: [], started: [], opened: [], lines: new Map(), cleared: new Set(), pulls: [], desk: null, ...extra };
}

/** The thread's desk, kept by the core at its place on this machine, holding `displays`. */
const DESK = { device_id: "mac", path: "hide:desk/thread/9" };
const desk = (displays: ViewDisplaySnapshot[]) => ({ ...DESK, displays });

const groups = (model: ReturnType<typeof threadList>) => [
  ...(model.views ? ["views"] : []),
  ...(model.missions.length ? ["missions"] : []),
  ...(model.work.length ? ["work"] : []),
  ...(model.pulls.length ? ["pulls"] : []),
  ...(model.browser.length ? ["browser"] : []),
  ...(model.files.length ? ["files"] : []),
];

describe("a thread's list", () => {
  it("draws no group that is empty, and only the groups that hold something, in their fixed order", () => {
    expect(groups(threadList(input()))).toEqual([]);
    expect(threadList(input()).count).toBe(0);
    expect(groups(threadList(input({ pulls: [pull(3)], outputs: [output("a")] })))).toEqual(["views", "pulls"]);
    expect(groups(threadList(input({ desk: desk([tab("notes", "file", "/repo/notes.md"), tab("b1", "browser")]), outputs: [output("a")] })))).toEqual(["views", "browser", "files"]);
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

  it("keeps an ended session dimmed after the ones still standing until its × clears it, and a running one whatever its key (D-C)", () => {
    const lines = new Map([line("done", { ended: true, mark: null, words: "끝남" }), line("live")].map((one) => [one.pane, one]));
    // Started first, it still comes after the running one, so 작업's first lines are the sessions at work (operator, 2026-12-11).
    expect(threadList(input({ started: ["done", "live"], lines })).work.map((one) => [one.pane, one.ended])).toEqual([["live", false], ["done", true]]);
    const cleared = new Set([listKey({ session: "done" }), listKey({ session: "live" })]);
    // A running session has no close, so a key for it clears nothing.
    expect(threadList(input({ started: ["done", "live"], lines, cleared })).work.map((one) => one.pane)).toEqual(["live"]);
  });

  // Review round 1, R2: a View cleared with × comes back when an agent opens it again, however it was looked at, by the
  // stamp the core moves on every open (`agent_opened_unix_ms`, shown as `opened_at_unix_ms`).
  it("takes a View off with its × until an agent opens it again, looked at or not", () => {
    const fresh = output("v1", false);
    const looked = output("v2", true);
    const stamps = new Map([["v1", 100], ["v2", 200]]);
    const cleared = new Set([listKey({ view: fresh, stamp: 100 }), listKey({ view: looked, stamp: 200 })]);
    expect(threadList(input({ outputs: [fresh, looked, output("v3")], stamps, cleared })).views?.lines.map((one) => one.id)).toEqual(["v3"]);
    // Opened again: the not-looked-at one with the same not-looked-at state, the looked-at one now read again.
    const reopened = new Map([["v1", 300], ["v2", 400]]);
    expect(threadList(input({ outputs: [fresh, output("v2", true)], stamps: reopened, cleared })).views?.lines.map((one) => one.id)).toEqual(["v1", "v2"]);
    // With no stamp the key falls back to whether it was looked at.
    expect(threadList(input({ outputs: [looked], cleared: new Set([listKey({ view: looked, stamp: null })]) })).views).toBeNull();
  });

  // Decision D-E: a cleared View that changed since is let go, so once read again it does not leave the list again.
  it("lets go of a cleared View's line once the View changed, and keeps the others", () => {
    const looked = output("v1", true);
    const kept = output("v2", true);
    const cleared = [listKey({ view: looked, stamp: null }), listKey({ view: kept, stamp: null }), listKey({ session: "p1" })];
    const reopened = output("v1", false);
    const key = (one: DeskOutput) => listKey({ view: one, stamp: null });
    expect(staleListKeys(cleared, [reopened, kept], key)).toEqual([cleared[0]]);
    expect(staleListKeys(cleared, [looked, kept], key)).toEqual([]);
  });

  // Review round 1, R4: the core's row keeps 12 Views and says it left older ones out; the list says so too.
  it("says the row left older Views out rather than count its twelve as all", () => {
    const outputs = Array.from({ length: 12 }, (_, at) => output(`v${at}`, true));
    const model = threadList(input({ outputs, more: true }));
    expect(model.views).toMatchObject({ total: 12, older: 7, more: true });
    expect(model.views?.all).toHaveLength(12);
  });

  // Review round 1, R6: a worker the thread started belongs to its listed mission before the operator opens it.
  it("lists a worker the thread started under its mission, never in 작업, opened or not", () => {
    const lines = new Map([line("cond"), line("worker"), line("mine")].map((one) => [one.pane, one]));
    const model = threadList(input({ missions: [mission("mission-141", "cond", ["worker"])], started: ["cond", "worker", "mine"], lines }));
    expect(model.missions[0]?.sessions.map((one) => one.pane)).toEqual(["cond", "worker"]);
    expect(model.work.map((one) => one.pane)).toEqual(["mine"]);
  });

  // Review round 1, R5: the core sends pull requests worst state first; the list unfolds the newest first.
  it("leaves out a session whose row and card are both gone, and lists the pull requests and the desk's browser tabs, newest first", () => {
    const model = threadList(input({
      started: ["gone"],
      pulls: [{ ...pull(1), state: "failed" }, pull(4), pull(3), pull(2)],
      desk: desk([tab("diff", "diff", "/repo/a.md"), tab("b1", "browser"), tab("card", "card"), tab("b2", "browser")]),
    }));
    expect(model.work).toEqual([]);
    expect(model.pulls.map((one) => one.number)).toEqual([4, 3, 2, 1]);
    expect(model.browser.map((one) => one.id)).toEqual(["b2", "b1"]);
    // The operator's changes tab is a document of its own in 파일 (review of PR 3917, R1); the card is a line's content.
    expect(model.files.map((one) => one.id)).toEqual(["diff"]);
    expect(model.count).toBe(7);
  });

  // Operator, thread #94, 2026-12-11: a file the operator opened on the thread's desk, such as a file name pressed in
  // the conversation, stood only as a tab, so the list stood empty beside it.
  it("lists the operator's change and outside-file tabs in 파일 as themselves, a View of the same file not hiding its changes, and leaves a card tab out (review of PR 3917, R1)", () => {
    const outputs = [output("plan")];
    const displays = [tab("changes", "diff", "/repo/plan.md"), tab("outside", "external"), tab("map", "card"), tab("notes", "file", "/repo/notes.md")];
    const model = threadList(input({ outputs, desk: desk(displays) }));
    expect(model.files.map((one) => [one.id, one.kind])).toEqual([["notes", "file"], ["outside", "external"], ["changes", "diff"]]);
  });

  it("lists the desk's file tabs no View of the thread shows, each file once, the last placed first", () => {
    // The session's View of a.md in its checkout, and the bot's own View of b.md on this desk (named by the desk's
    // place, on a device's checkout), both in 볼 것.
    const session = { ...output("a"), id: "d2" };
    const bot = { ...output("d4"), device_id: DESK.device_id, checkout: DESK.path, path: "/repo/b.md" };
    const displays = [
      tab("d1", "file", "/repo/a.md"),
      // A tab of this desk whose id another desk's View has: ids are each desk's own, so it is still the operator's.
      tab("d2", "file", "/repo/e.md"),
      tab("d3", "browser"),
      { ...tab("d4", "file", "/repo/b.md"), origin: { device_id: "mini", path: "/repo" } },
      tab("d5", "file", "/repo/d.md"),
      tab("d6", "file", "/repo/c.md"),
    ];
    const model = threadList(input({ outputs: [session, bot], desk: desk(displays) }));
    expect(model.files.map((one) => one.id)).toEqual(["d6", "d5", "d2"]);
    expect(model.count).toBe(2 + 1 + 3);
    // A View cleared from 볼 것 with × is still the thread's, so its file does not move to 파일.
    const cleared = new Set([listKey({ view: session, stamp: null }), listKey({ view: bot, stamp: null })]);
    expect(threadList(input({ outputs: [session, bot], desk: desk(displays), cleared })).files.map((one) => one.id)).toEqual(["d6", "d5", "d2"]);
    // The same path on another machine is another file.
    const elsewhere = { ...tab("d7", "file", "/repo/a.md"), origin: { device_id: "mini", path: "/repo" } };
    expect(threadList(input({ outputs: [session], desk: desk([elsewhere]) })).files.map((one) => one.id)).toEqual(["d7"]);
  });

  // Operator, thread #94, 2026-12-11: a head chip's map stood in the content while no line of the list read picked. The
  // line of the tab in front reads picked, each kind of tab by what it shows.
  it("names the line of the tab the desk shows in front: a mission's map, a pull request's card, a desk tab, a View's file", () => {
    const session = output("a");
    const displays = [tab("d1", "file", "/repo/a.md"), tab("d2", "browser"), tab("d3", "file", "/repo/x.md")];
    const model = threadList(input({ outputs: [session], missions: [mission("m1", "cond")], pulls: [pull(7)], desk: desk(displays) }));
    // The card a pull request opens as, in the project the catalog lists it under (`pullRequestCard`).
    const pullCard = (one: SessionPull): DetailItem => ({ kind: "pull_request", workspace_id: "w", number: one.number });
    const card = (item: DetailItem): ViewDisplaySnapshot => ({ ...tab("d9", "card"), card: item });
    const shown = (front: ViewDisplaySnapshot) => shownLine(model, DESK, front, pullCard);
    expect(shown(card({ kind: "mission", mission: "m1" }))).toBe(pickKey.mission("m1"));
    expect(shown(card({ kind: "mission", mission: "m2" })), "a mission the thread does not record").toBeNull();
    expect(shown(card({ kind: "pull_request", workspace_id: "w", number: 7 }))).toBe(pickKey.pull(pull(7)));
    expect(shown(card({ kind: "pull_request", workspace_id: "other", number: 7 })), "the same number in another project").toBeNull();
    expect(shown(displays[1]!)).toBe(pickKey.tab(displays[1]!));
    expect(shown(displays[2]!), "a file the operator opened there").toBe(pickKey.tab(displays[2]!));
    expect(shown(displays[0]!), "the tab showing the session's View of its file").toBe(pickKey.view(session));
  });
});

describe("urgentSessions", () => {
  it("puts sessions in the core's sibling rank, the list's order among equals and a session with no row last", () => {
    const sessions = [line("rest", { rank: 5 }), line("none", { rank: null }), line("works", { rank: 2 }), line("asks", { rank: 0 }), line("works too", { rank: 2 })];
    expect(urgentSessions(sessions).map((one) => one.pane)).toEqual(["asks", "works", "works too", "rest", "none"]);
  });
});
