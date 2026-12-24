// @vitest-environment jsdom
// The phone's missions tab and mission page (docs/UI_BEHAVIOR.md, The phone
// app; PRD mobile-companion-ui B28, B31, B33-B36, B45): the desktop's four
// groups, the answer to a Conductor decision as one request, and the reasons
// a refused answer shows in the desktop's words.
import { act } from "react";
import { afterEach, expect, it, vi } from "vitest";
import { missionOpen } from "../missions";
import type { MissionAttentionReason } from "../snapshot";
import { missionEntries } from "./missionModel";
import type { PhoneMission, PhoneMissionNode, ServerFrame } from "./protocol";
import { freshPage, importPhoneApp, pageRoot, pairOn, ON_VIEW } from "./testPage";
import { notice } from "../../test/notices";

vi.hoisted(() => {
  HTMLCanvasElement.prototype.getContext = () => null;
});

class FakeSocket {
  static CONNECTING = 0;
  static OPEN = 1;
  static instances: FakeSocket[] = [];
  readyState = 1;
  sent: Record<string, unknown>[] = [];
  onopen: (() => void) | null = null;
  onmessage: ((event: { data: string }) => void) | null = null;
  onclose: (() => void) | null = null;
  onerror: (() => void) | null = null;
  constructor() {
    FakeSocket.instances.push(this);
  }
  send(data: string) {
    this.sent.push(JSON.parse(data) as Record<string, unknown>);
  }
  close() {}
}

function node(key: string, status: PhoneMissionNode["status"], over: Partial<PhoneMissionNode> = {}): PhoneMissionNode {
  return {
    key, title: `Step ${key}`, kind: "change", depends_on: [], status, blocked: null, delivery: "pr", pr: null, pr_state: null, base_pr: null, stage: null,
    attention: null, landing: null, agent_runtime: "running", worker_agent: "claude", agent: null, escalation: null, ...over,
  };
}

function mission(id: string, over: Partial<PhoneMission> = {}): PhoneMission {
  return {
    id, title: `Mission ${id}`, device_id: "local", device_label: null, status: "running", decision: null, question: null, answer: null, answer_failed: null,
    landing_order: [], created_at_unix_ms: 1_000, started_at_unix_ms: 1_000, closed_at_unix_ms: null, stale: false,
    conductor: { present: true, takes_answers: true, name: "Conductor", agent_kind: "claude", agent: null }, nodes: [], ...over,
  };
}

/** A mission waiting on a decision with two choices, the second step stopped by it. */
function deciding(over: Partial<PhoneMission> = {}): PhoneMission {
  return mission("m-turn", {
    decision: "Merge now?",
    question: { key: 4, why: "CI is green", options: ["Merge", "Wait"], recommend: 1, node: "b", asked_at_unix_ms: 5_000 },
    nodes: [node("a", "done", { pr: 1, pr_state: "merged" }), node("b", "working")],
    ...over,
  });
}

const closed = (id: string, at: number, status: PhoneMission["status"] = "done") => mission(id, { status, created_at_unix_ms: at - 10, closed_at_unix_ms: at, nodes: [node("a", "done")] });

/** A phone paired and connected to a fake hided that has listed the given missions. */
/**
 * The missions a computer's core lists in 내 차례 (mission-135): an open one with anything that awaits the operator, a finished one
 * only while its core still asks something of it.
 */
function asked(items: readonly PhoneMission[]): string[] {
  return items.filter((one) => (missionOpen(one) ? missionEntries([one], listing([one.id]))[0]!.turn.length > 0 : (one.asks?.length ?? 0) > 0)).map((one) => one.id);
}

/** The computer's notice list standing missions `ids` in 내 차례, counted as its core counts them. */
function listing(ids: string[]): Extract<ServerFrame, { type: "notices" }> {
  return {
    type: "notices",
    items: ids.map((id) => notice("mission_ask", { kind: "mission", device: "local", id }, "needs_you")),
    omitted: 0,
    needs_you: ids.length,
  };
}

async function connect(items: PhoneMission[]) {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.stubGlobal("CSS", { escape: (value: string) => value });
  vi.stubGlobal("WebSocket", FakeSocket);
  FakeSocket.instances = [];
  await freshPage();
  const { App } = await import("./App");
  const connection = await import("./connection");
  const store = await import("./store");
  const container = document.createElement("div");
  document.body.append(container);
  const root = pageRoot(container);
  await pairOn(connection);
  // This page's own socket, the only one: another would be a connection an earlier test left running.
  expect(FakeSocket.instances).toHaveLength(1);
  const socket = FakeSocket.instances[0]!;
  const serve = (frame: ServerFrame) => act(async () => socket.onmessage?.({ data: JSON.stringify(frame) }));
  await act(async () => socket.onopen?.());
  await serve({ type: "hello", mac_name: "Mac", phone_id: "phone-a", name: null, vapid_public_key: "key", notifications: "off" });
  await serve({ type: "agents", groups: [], devices: [], interface_language: "en", color_theme: null });
  await serve({ type: "missions", items, failed: false });
  await serve(listing(asked(items)));
  await act(async () => root.render(<App />));
  // Presses `selector` once the page draws it: a page the press opened may still be drawing its parts.
  const click = (selector: string) =>
    act(async () => {
      const element = await vi.waitFor(() => {
        const found = container.querySelector<HTMLElement>(selector);
        if (!found) throw new Error(`nothing drawn at ${selector}`);
        return found;
      });
      element.click();
    });
  const answers = () => socket.sent.filter((message) => message.type === "answer_mission");
  // Unmounting ends the connection's timers and socket too: a reconnect left running would open its socket in the next test's
  // page, which would then serve frames to it.
  const unmount = () =>
    act(async () => {
      root.unmount();
      connection.stop();
    }).then(() => container.remove());
  return { container, socket, serve, click, answers, connection, store, unmount };
}

importPhoneApp();

afterEach(() => {
  vi.unstubAllGlobals();
});

const typeInto = (input: HTMLInputElement, value: string) =>
  act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, value);
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });

it("lists missions in the desktop's four groups, and folds 끝남 to the last three", async () => {
  const items = [
    deciding(),
    mission("m-run", { nodes: [node("a", "done"), node("b", "working"), node("c", "planned"), node("d", "planned")] }),
    mission("m-merge", { status: "merge_wait", nodes: [node("a", "done", { pr: 7, pr_state: "mergeable" })] }),
    closed("c1", 9_000),
    closed("c2", 8_000),
    closed("c3", 7_000, "cancelled"),
    closed("c4", 6_000),
  ];
  const { container, click, unmount } = await connect(items);
  try {
    // Only 알림 carries a number on the bar (mission-131); the missions waiting on the operator say so in their group.
    expect(container.querySelector('[data-phone-tab="missions"]')!.getAttribute("data-phone-tab-count")).toBeNull();
    await click('[data-phone-tab="missions"]');

    const groups = [...container.querySelectorAll("[data-phone-mission-group]")];
    expect(groups.map((group) => [group.getAttribute("data-phone-mission-group"), group.getAttribute("data-phone-mission-group-count")])).toEqual([
      ["turn", "1"], ["running", "1"], ["merge_wait", "1"], ["closed", "4"],
    ]);
    // The row says what waits, and counts the steps done of all.
    expect(container.querySelector('[data-phone-mission="m-turn"] [data-phone-mission-line]')!.getAttribute("data-phone-mission-line")).toBe("decision");
    expect(container.querySelector('[data-phone-mission="m-turn"] [data-phone-mission-counts]')!.textContent).toBe("1/2");
    expect(container.querySelector('[data-phone-mission="m-run"] [data-phone-mission-counts]')!.textContent).toBe("1/4");

    const shown = () => [...container.querySelectorAll('[data-phone-mission-state="closed"]')].map((row) => row.getAttribute("data-phone-mission"));
    expect(shown()).toEqual(["c1", "c2", "c3"]);
    await click('[data-phone-fold="closed"]');
    expect(shown()).toEqual(["c1", "c2", "c3", "c4"]);
  } finally {
    await unmount();
  }
});

it("distinguishes a thread answer from an older computer's waiting answer in the phone list", async () => {
  const answer = { key: 4, text: "Wait", option: 2 };
  const thread = deciding({ id: "thread", answer });
  thread.conductor.thread = { thread: 7 };
  const pane = deciding({ id: "pane", answer: { ...answer, state: "waiting" } });
  const { container, click, unmount } = await connect([thread, pane]);
  try {
    await click('[data-phone-tab="missions"]');
    const line = (id: string) => container.querySelector(`[data-phone-mission="${id}"] [data-phone-mission-line]`)?.textContent;
    expect(line("thread")).toBe("Answered");
    expect(line("pane")).toBe("Answer sent · waiting to deliver");
  } finally {
    await unmount();
  }
});

it("draws a 내 차례 row as the desktop's, the turn mark and the line in the operator's colour with no pill and no `!`, says no Conductor holds a mission, and still opens a row on a press (list-tidy option 가)", async () => {
  const items = [
    deciding(),
    mission("m-gone", { conductor: { present: false, takes_answers: false, name: "Conductor", agent_kind: "claude", agent: null }, nodes: [node("a", "done"), node("b", "planned")] }),
  ];
  const { container, click, unmount } = await connect(items);
  try {
    await click('[data-phone-tab="missions"]');
    const row = (id: string) => container.querySelector(`[data-phone-mission="${id}"]`)!;
    for (const id of ["m-turn", "m-gone"]) {
      expect(row(id).querySelector("[data-phone-mission-pill]"), id).toBeNull();
      expect(row(id).querySelector("[data-phone-mission-mark]")?.getAttribute("data-mark"), id).toBe("turn");
      expect(row(id).querySelector("[data-phone-mission-line]")?.className, id).toContain("text-mission-hold");
    }
    expect(row("m-gone").querySelector("[data-phone-mission-line]")?.textContent).toBe("No Conductor · Left: 1 nodes");
    for (const id of ["m-turn", "m-gone"]) expect(container.querySelector(`[data-phone-mission="${id}"]`)!.textContent).not.toContain("!");
    await click('[data-phone-mission="m-gone"]');
    expect(container.querySelector('[data-phone-mission-page="m-gone"]')).not.toBeNull();
  } finally {
    await unmount();
  }
});

it("says there are no missions when the record is empty, and draws nothing for a record the core could not read but the unreadable line", async () => {
  const { container, click, serve, unmount } = await connect([]);
  try {
    await click('[data-phone-tab="missions"]');
    expect(container.querySelector('[data-phone-missions-state="empty"]')!.textContent).toContain("/hide-mission");
    await serve({ type: "missions", items: [], failed: true });
    expect(container.querySelector('[data-phone-missions-state="unreadable"]')).not.toBeNull();
    expect(container.querySelector("[data-phone-mission-group]")).toBeNull();
  } finally {
    await unmount();
  }
});

it("says under the list how many missions and, on a finished mission's page, how many steps the Mac left out of the frame", async () => {
  const stripped = mission("c-old", { status: "done", created_at_unix_ms: 100, closed_at_unix_ms: 200, nodes: [], nodes_omitted: 64 });
  const { container, click, serve, unmount } = await connect([mission("m-run", { nodes: [node("a", "working")] }), stripped]);
  try {
    await click('[data-phone-tab="missions"]');
    expect(container.querySelector("[data-phone-missions-omitted]")).toBeNull();
    await serve({ type: "missions", items: [mission("m-run", { nodes: [node("a", "working")] }), stripped], failed: false, omitted: 3 });
    expect(container.querySelector("[data-phone-missions-omitted]")!.textContent).toBe("3 more missions are not shown here · see them on the desktop");
    await click('[data-phone-mission-state="closed"]');
    expect(container.querySelector("[data-phone-mission-steps-omitted]")!.getAttribute("data-phone-mission-steps-omitted")).toBe("64");
    // No count of steps the page does not hold.
    expect(container.querySelector("[data-phone-head-line]")!.textContent).toMatch(/^Finished · .* · took/);
  } finally {
    await unmount();
  }
});

it("opens a step's worker only when the phone's list holds that row", async () => {
  const listed = { device_id: "local", pane_id: "w1:p2" };
  const cut = { device_id: "local", pane_id: "w1:p9" };
  const { container, click, serve, socket, unmount } = await connect([mission("m-run", { conductor: { present: true, takes_answers: true, name: "Conductor", agent_kind: "claude", agent: cut }, nodes: [node("a", "working", { agent: listed }), node("b", "working", { agent: cut })] })]);
  try {
    const row = {
      kind: "agent" as const, ...listed, root_pane_id: listed.pane_id, group: "working" as const, mark: "going" as const, wait: null, descendants_working: 0, agent_kind: "claude",
      title: "worker", place: null, device_label: null, changed_at_unix_ms: null, line: null, status_code: "working" as const, demand: "none", emphasized: false, holds_notification: false,
    };
    await serve({ type: "agents", groups: [{ group: "working", count: 2, rows: [row] }], omitted: 1, devices: [], interface_language: "en", color_theme: null });
    await click('[data-phone-tab="missions"]');
    await click('[data-phone-mission="m-run"]');
    expect(container.querySelector('[data-phone-step="a"]')).not.toBeNull();
    expect(container.querySelector('[data-phone-step="b"]')?.getAttribute("aria-disabled")).toBe("true");
    expect(container.querySelector("[data-phone-mission-chat]"), "the Conductor's row was left out too").toBeNull();
    // Once its row is listed, the head's button opens its conversation.
    await serve({ type: "agents", groups: [{ group: "working", count: 2, rows: [row, { ...row, ...cut, root_pane_id: cut.pane_id, mark: "waiting" as const }] }], omitted: 0, devices: [], interface_language: "en", color_theme: null });
    expect(container.querySelector("[data-phone-mission-chat]")?.getAttribute("aria-label")).toBe("Chat · Conductor");
    await click('[data-phone-step="a"]');
    expect(socket.sent.filter((message) => message.type === "open").map((message) => message.pane_id)).toEqual(["w1:p2"]);
  } finally {
    await unmount();
  }
});

it("unfolds a step others checked into its sessions, folded until it is pressed, each opening while the phone's list holds it (operator decision 2026-12-22)", async () => {
  const pane = (id: string) => ({ device_id: "local", pane_id: id });
  const checkers = [{ kind: "review" as const, agent: "agy", state: "pass" as const, bound: true, row: pane("w1:p3") }, { kind: "verify" as const, agent: "claude", state: "open" as const, bound: true }];
  const nodes = [node("now", "working", { agent: pane("w1:p2"), checkers }), node("old", "done", { agent: pane("w1:p2"), checkers })];
  const { container, click, serve, socket, unmount } = await connect([mission("m-run", { nodes })]);
  try {
    const row = {
      kind: "agent" as const, group: "working" as const, mark: "going" as const, wait: null, descendants_working: 0, agent_kind: "claude",
      title: "worker", place: null, device_label: null, changed_at_unix_ms: null, line: null, status_code: "working" as const, demand: "none", emphasized: false, holds_notification: false,
    };
    await serve({ type: "agents", groups: [{ group: "working", count: 2, rows: ["w1:p2", "w1:p3"].map((id) => ({ ...row, ...pane(id), root_pane_id: id })) }], omitted: 0, devices: [], interface_language: "en", color_theme: null });
    await click('[data-phone-tab="missions"]');
    await click('[data-phone-mission="m-run"]');
    const step = (key: string) => container.querySelector<HTMLElement>(`[data-phone-step="${key}"]`)!;
    // What is folded is there to unfold, and is neither pressed nor read out.
    const sessions = (key: string) => [...container.querySelectorAll<HTMLElement>(`[data-phone-step-sessions="${key}"] [data-phone-step-session]`)].filter((one) => !one.closest("[inert]")).map((one) => [one.dataset.phoneStepSession, one.getAttribute("aria-disabled")]);
    expect([sessions("now"), sessions("old"), step("now").getAttribute("aria-expanded")]).toEqual([[], [], "false"]);
    // The step's own press unfolds and folds it, and opens nothing.
    await click('[data-phone-step="now"]');
    await click('[data-phone-step="old"]');
    expect(sessions("now")).toEqual([["work", "false"], ["review", "false"], ["verify", "true"]]);
    await click('[data-phone-step="now"]');
    expect([sessions("now").length, sessions("old").length, step("old").getAttribute("aria-expanded")]).toEqual([0, 3, "true"]);
    const opened = () => socket.sent.filter((message) => message.type === "open").map((message) => message.pane_id);
    expect(opened()).toEqual([]);
    await click('[data-phone-step-sessions="old"] [data-phone-step-session="review"]');
    expect(opened()).toEqual(["w1:p3"]);
  } finally {
    await unmount();
  }
});

it("says a done step's end once and where it goes only when the head does not, and a worked one's time from the Mac's start time", async () => {
  const worker = { device_id: "local", pane_id: "w1:p2" };
  const now = Date.now();
  const page = mission("m-steps", { destination: "main", nodes: [
    node("a", "done", { pr: 80, pr_state: "merged", landing: { state: "landed", proof: { by: "merged" } } }),
    node("b", "working", { agent: worker, worked_at_unix_ms: now - 4 * 60_000 }),
    // A Mac that predates the start time sends none: the line has no time.
    node("c", "working"),
    // Nobody has started it: its title alone.
    node("d", "planned", { depends_on: ["b"], agent_runtime: null }),
  ] });
  const { container, click, serve, unmount } = await connect([page]);
  try {
    const row = {
      kind: "agent" as const, ...worker, root_pane_id: worker.pane_id, group: "working" as const, mark: "going" as const, wait: null, descendants_working: 0, agent_kind: "claude",
      title: "Measure memory", place: null, device_label: null, changed_at_unix_ms: null, line: null, status_code: "working" as const, demand: "none", emphasized: false, holds_notification: false,
    };
    await serve({ type: "agents", groups: [{ group: "working", count: 1, rows: [row] }], devices: [], interface_language: "en", color_theme: null });
    await click('[data-phone-tab="missions"]');
    await click('[data-phone-mission="m-steps"]');
    const line = (key: string) => container.querySelector(`[data-phone-step="${key}"] [data-phone-step-line]`)?.textContent;
    expect(container.querySelector("[data-phone-head-line]")?.textContent).toBe("1 of 4 steps done · into main");
    expect(line("a")).toBe("Merged");
    expect(container.querySelector('[data-phone-step="a"] [data-phone-step-pr]')?.textContent).toBe("#80");
    expect(line("b")).toBe("Measure memory · Working · 4m");
    expect(line("c")).toBe("Working");
    expect(container.querySelector('[data-phone-step="d"]'), "a step not started is listed").not.toBeNull();
    expect(line("d")).toBeUndefined();
  } finally {
    await unmount();
  }
});

// PRD core-wait D-17, B4 and option A of the operator's decision on pull request 2848: a waiting step whose pull request closed
// without a merge says so and whose turn it is in its state word's place, its dot failed.
it("says how a waiting step's wait failed on a pull request that closed without a merge, and whose turn that is", async () => {
  const page = mission("m-wait", { nodes: [
    node("vendor", "working", { kind: "wait", delivery: null, agent_runtime: null, worker_agent: null, pr: 2528, external_pr: 2528, external_base: "main", external_state: "closed", wait_target: { pr: 2528 }, wait_outcome: "closed_unmerged", attention: { reason: "pr_closed", pr: 2528, to: "conductor", since_unix_ms: Date.now() } }),
  ] });
  const { container, click, unmount } = await connect([page]);
  try {
    await click('[data-phone-tab="missions"]');
    await click('[data-phone-mission="m-wait"]');
    const step = container.querySelector('[data-phone-step="vendor"]');
    expect(step?.querySelector("[data-phone-step-line]")?.textContent).toBe("closed without merge · Conductor's turn");
    expect(step?.getAttribute("aria-label")).toContain("closed without merge");
    expect(stepOf(container, "vendor")).toMatchObject({ dot: "failed", pr: null });
    expect(stepOf(container, "vendor").name).toContain("closed without merge · Conductor's turn");
  } finally {
    await unmount();
  }
});

// Opus review O1: the phone's frame carries a failed CI wait's checks and a read that could not say, so its row says them as the desktop's card does.
it("says in a waiting step's row and in its name how its CI failed and what could not be read, as the desktop's card draws it", async () => {
  const page = mission("m-ci", { nodes: [
    node("ci", "working", { kind: "wait", delivery: null, agent_runtime: null, worker_agent: null, wait_target: { ci: 12 }, wait_outcome: "ci_failed", wait_checks: ["rust workspace", "web e2e"], attention: { reason: "ci_failed", pr: 12, to: "conductor", since_unix_ms: Date.now() } }),
    node("read", "working", { kind: "wait", delivery: null, agent_runtime: null, worker_agent: null, wait_target: { pr: 13 }, unread: true }),
    // A wait on free memory arrives as its own field, never in `wait_target` (mission-151).
    node("mem", "working", { kind: "wait", delivery: null, agent_runtime: null, worker_agent: null, wait_memory: "4GB", unread: true, wait_unread: "available" }),
    // So does a wait on a command, with its last run.
    node("run", "working", { kind: "wait", delivery: null, agent_runtime: null, worker_agent: null, wait_run: { command: "test -f /tmp/done", every_secs: 60, timeout_secs: 300 }, wait_last_run: { at_unix_ms: Date.now() - 120_000, ended: "exited", code: 1 } }),
  ] });
  const { container, click, unmount } = await connect([page]);
  try {
    await click('[data-phone-tab="missions"]');
    await click('[data-phone-mission="m-ci"]');
    const name = (key: string) => stepOf(container, key).name;
    expect(stepOf(container, "ci").dot).toBe("failed");
    expect(name("ci")).toContain("CI failed · rust workspace and 1 more · Conductor's turn");
    expect(name("read")).toContain("couldn't check · reading again");
    expect(name("mem")).toContain("if memory is free · 4GB available");
    expect(name("mem")).toContain("can't read available memory");
    // The row names no command: that is the desktop panel's (operator decision d1).
    expect(name("run")).toContain("if the command exits 0 · every 1m");
    expect(name("run")).not.toContain("test -f /tmp/done");
    // The page's clock moves by the minute, so the run reads one or two minutes ago.
    expect(name("run")).toMatch(/last run [12]m ago · exit 1/);
    expect(container.querySelector('[data-phone-step="ci"] [data-phone-step-line]')?.textContent).toBe("CI failed · rust workspace and 1 more · Conductor's turn");
  } finally {
    await unmount();
  }
});

it("counts a step's time only while its worker works: a stopped or sleeping step says so with no time, and one owed to the operator says why in its colour", async () => {
  const now = Date.now();
  const forty = now - 40 * 60_000;
  const page = mission("m-pace", { nodes: [
    node("stopped", "working", { worked_at_unix_ms: forty, work: { state: "stopped" } }),
    node("asleep", "working", { worked_at_unix_ms: forty, work: { state: "asleep" } }),
    node("owed", "working", { worked_at_unix_ms: forty, attention: { reason: "worker_ended", pr: null, to: "operator", since_unix_ms: now } }),
    node("merge", "done", { pr: 37, pr_state: "mergeable", merge: { by: "operator", state: "due", why: "DB review", prs: [37] }, landing: { state: "left", action: "merge" } }),
    node("both", "working", { work: { state: "asleep" }, attention: { reason: "worker_ended", pr: null, to: "operator", since_unix_ms: now } }),
  ] });
  const { container, click, unmount } = await connect([page]);
  try {
    await click('[data-phone-tab="missions"]');
    await click('[data-phone-mission="m-pace"]');
    const line = (key: string) => container.querySelector(`[data-phone-step="${key}"] [data-phone-step-line]`)?.textContent;
    const turn = (key: string) => container.querySelector(`[data-phone-step="${key}"]`)?.getAttribute("data-phone-step-turn");
    expect(line("stopped")).toBe("Stopped");
    expect(line("asleep")).toBe("Worker asleep");
    expect(turn("stopped")).toBeNull();
    // Owed to the operator: why, then 내 차례.
    expect(turn("owed")).toBe("true");
    expect(line("owed")).toBe("Worker ended with work left · Needs you");
    expect(line("owed")).not.toMatch(/\d+m/);
    // A merge that is the operator's now is the row's turn too.
    expect(turn("merge")).toBe("true");
    expect(["stopped", "asleep", "owed", "merge"].map((key) => stepOf(container, key).dot)).toEqual(["stopped", "waiting", "turn", "turn"]);
    // Its line says the operator's turn; that its worker sleeps is in its name.
    expect(stepOf(container, "both")).toMatchObject({ dot: "turn", line: "Worker ended with work left · Needs you" });
    expect(stepOf(container, "both").name).toContain("Worker asleep");
  } finally {
    await unmount();
  }
});

it("says in the row and its name why its Conductor set a step waiting and how long it still waits (B21)", async () => {
  const now = Date.now();
  const delayed = mission("m-wait", { nodes: [
    node("a", "working", { wait: { why: "disk", until_unix_ms: now + 40 * 60_000, mission: true } }),
    node("b", "planned", { wait: { why: "morning check", until_unix_ms: now + 90 * 60_000, mission: false } }),
    node("c", "planned"),
  ] });
  const { container, click, unmount } = await connect([delayed]);
  try {
    await click('[data-phone-tab="missions"]');
    await click('[data-phone-mission="m-wait"]');
    expect(stepOf(container, "a").name).toContain("Waiting · 40m left · disk");
    const line = (key: string) => container.querySelector(`[data-phone-step="${key}"] [data-phone-step-line]`)?.textContent;
    expect(line("a")).toBe("Waiting · 40m left · disk");
    expect(line("b")).toMatch(/^Waiting · [12]h left · morning check$/);
    expect(line("c")).toBeUndefined();
  } finally {
    await unmount();
  }
});

// B2 review, finding 4: the phone counts the Conductor's held notices and says, on its safety net, that the Conductor has not got the news and why, as the desktop does.
it("counts the Conductor's held notices and says on the safety net that it has not got the news", async () => {
  const now = Date.now();
  const held = [{ key: "a", title: "Step a", reason: "warning_stopped" as const, pr: null, since_unix_ms: now - 25 * 60_000 }];
  const nodes = [node("a", "working")];
  const notices = mission("m-notice", { nodes, conductor_letters: { count: 0, notices: 1, reason: "draft", since_unix_ms: now - 3 * 60_000 } });
  const untold = mission("m-untold", { nodes, safety_net: { conductor_present: true, since_unix_ms: now - 25 * 60_000, nodes: held, notice_held: "draft" } });
  const { container, click, unmount } = await connect([notices, untold]);
  try {
    await click('[data-phone-tab="missions"]');
    expect(container.querySelector('[data-phone-mission="m-notice"] [data-phone-mission-line]')?.textContent).toBe("Notices waiting for the Conductor: 1 · unsent text in the Conductor's input: send or clear it");
    await click('[data-phone-mission="m-untold"]');
    const line = container.querySelector("[data-phone-safety-net-untold]")!;
    expect(line.getAttribute("data-phone-safety-net-untold")).toBe("draft");
    expect(line.textContent).toBe("The Conductor has not got this news yet · unsent text in its input");
  } finally {
    await unmount();
  }
});

it("draws the raises its Conductor has not settled as one safety net card with a line per held step, and folds the lines the Conductor skipped on its own", async () => {
  const now = Date.now();
  const held = ["a", "b", "c", "d", "e"].map((key) => ({ key, title: `Step ${key}`, reason: "worker_ended" as const, pr: null, since_unix_ms: now - 25 * 60_000 }));
  const nodes = held.map((one) => node(one.key, "working", { attention: { reason: "worker_ended", pr: null, to: "conductor", since_unix_ms: one.since_unix_ms } }));
  const skip = { node: "a", title: "Step a", line: "check", kind: "check" as const, reason: "no check command in this repo", by: "conductor", at_unix_ms: now - 5 * 60_000 };
  const silent = mission("m-net", { nodes, safety_net: { conductor_present: true, since_unix_ms: now - 25 * 60_000, nodes: held }, skipped_alone: [skip] });
  const gone = mission("m-gone", { nodes, conductor: { present: false, takes_answers: false, name: "Conductor", agent_kind: "claude", agent: null }, safety_net: { conductor_present: false, since_unix_ms: now - 25 * 60_000, nodes: held } });
  const { container, click, serve, unmount } = await connect([silent, gone]);
  try {
    await click('[data-phone-tab="missions"]');
    expect(container.querySelector('[data-phone-mission="m-net"] [data-phone-mission-line]')?.textContent).toBe("5 stuck · The Conductor has not settled them yet");
    await click('[data-phone-mission="m-net"]');
    const net = container.querySelector('[data-phone-safety-net="present"]')!;
    expect(net.querySelector("[data-phone-safety-net-head]")?.textContent).toBe("5 stuck items unchanged for 25m");
    expect([...net.querySelectorAll("[data-phone-held-step]")].map((row) => row.textContent)).toEqual(held.map((one) => `${one.title}Worker ended with work left · for 25m`));
    // Each held card waits on its Conductor, never the operator's turn.
    expect(container.querySelector('[data-phone-step="a"] [data-phone-step-line]')?.textContent).toBe("Conductor's turn · Worker ended with work left");
    expect(container.querySelector('[data-phone-step="a"][data-phone-step-turn]')).toBeNull();
    expect(container.querySelector('[data-phone-mission-decided="folded"]')?.textContent).toContain("Decided by the Conductor 1");
    await click('[data-phone-fold="decided:m-net"]');
    expect(container.querySelector('[data-phone-skip="a:check"]')?.textContent).toBe("Step acheck skipped · no check command in this repoconductor · 5m");
    await click('[data-phone-back="missions"]');
    await click('[data-phone-mission="m-gone"]');
    expect(container.querySelector('[data-phone-safety-net="absent"] [data-phone-safety-net-head]')?.textContent).toBe("No Conductor conducts this mission · 5 stuck");
    await serve({ type: "missions", items: [gone], failed: false });
    await serve({ type: "missions", items: [gone, silent], failed: false });
    await click('[data-phone-back="missions"]');
    await click('[data-phone-mission="m-net"]');
    expect(container.querySelector('[data-phone-mission-decided="folded"]')).not.toBeNull();
  } finally {
    await unmount();
  }
});

// A Mac updated before its phone sends reasons the phone has no words for: the step asks for a look and everything beside it
// draws. A newer reason crosses under the one the 1.5.2 app knows, and this app reads its own (`released_reason` in the core).
it("draws a mission raised for a reason it has no words for, and reads a newer reason that crossed under an older one", async () => {
  const now = Date.now();
  const unknown = "a_reason_of_a_newer_core" as MissionAttentionReason;
  const unlinked = { reason: "merged_unproven" as const, raised_as: "work_unlinked" as const, pr: 7, since_unix_ms: now - 25 * 60_000 };
  const newer = { reason: unknown, pr: null, since_unix_ms: now - 25 * 60_000 };
  const held = [{ key: "a", title: "Step a", ...newer }, { key: "b", title: "Step b", ...unlinked }];
  const one = mission("m-newer", {
    conductor: { present: false, takes_answers: false, name: "Conductor", agent_kind: "claude", agent: null },
    nodes: [node("a", "working", { attention: { ...newer, to: "conductor" } }), node("b", "working", { pr: 7, attention: { ...unlinked, to: "conductor" } }), node("c", "done")],
    safety_net: { conductor_present: false, since_unix_ms: now - 25 * 60_000, nodes: held },
  });
  const { container, click, unmount } = await connect([one, mission("m-beside", { nodes: [node("a", "working")] })]);
  try {
    await click('[data-phone-tab="missions"]');
    expect([...container.querySelectorAll("[data-phone-mission]")].map((row) => row.getAttribute("data-phone-mission")).sort()).toEqual(["m-beside", "m-newer"]);
    await click('[data-phone-mission="m-newer"]');
    expect([...container.querySelectorAll("[data-phone-held-step]")].map((row) => row.textContent)).toEqual(["Step aNeeds a look · for 25m", "Step bThe new work's pull request is not linked yet · for 25m"]);
    const line = (key: string) => container.querySelector(`[data-phone-step="${key}"] [data-phone-step-line]`)?.textContent;
    expect([line("a"), line("b")]).toEqual(["Conductor's turn · Needs a look", "Conductor's turn · The new work's pull request is not linked yet"]);
    expect(container.querySelector('[data-phone-step="c"]')).not.toBeNull();
  } finally {
    await unmount();
  }
});

// mission-144 E4, E5: the phone's card draws the held rows with their ⋯, the card's `Conductor에게 다시 맡기기` on its own line under
// them where 대화 stood, and the parent told first; each press is one `settle_mission_net`, which hided turns into the desktop's one
// event, and a refusal from hided is told on the card with its choices back. An older core lists no choice and keeps today's card.
it("settles the safety net from the phone in one press each, says the parent told first, and tells hided's refusal on the card", async () => {
  const now = Date.now();
  const held = [
    { key: "a", title: "Step a", reason: "warning_stopped" as const, pr: null, since_unix_ms: now - 43 * 60_000, choices: ["resume" as const, "drop" as const] },
    { key: "b", title: "Step b", reason: "worker_ended" as const, pr: null, since_unix_ms: now - 30 * 60_000, choices: ["resume" as const] },
  ];
  const nodes = [node("a", "working"), node("b", "working")];
  const net = { conductor_present: true, since_unix_ms: now - 43 * 60_000, nodes: held, choices: ["hand_back" as const], parent_told: { agent_id: "agent-86", name: "#86", thread: 86, told_at_unix_ms: now - 23 * 60_000 } };
  const offered = mission("m-net", { nodes, safety_net: net });
  // An older core lists no choice; its Conductor's row is on the list, so the card offers its conversation as it always did.
  const conductorRow = { kind: "agent", device_id: "local", pane_id: "w1:c", root_pane_id: "w1:c", group: "working", mark: "going", wait: null, descendants_working: 0, agent_kind: "claude", title: "Conductor", place: "shop", device_label: null, changed_at_unix_ms: 1_000, line: null, status_code: "working", demand: "none", emphasized: false, holds_notification: false };
  const older = mission("m-old", { nodes, conductor: { present: true, takes_answers: true, name: "Conductor", agent_kind: "claude", agent: { device_id: "local", pane_id: "w1:c" } }, safety_net: { conductor_present: true, since_unix_ms: net.since_unix_ms, nodes: held.map((one) => ({ ...one, choices: undefined })) } });
  const { container, click, serve, socket, unmount } = await connect([offered, older]);
  await serve({ type: "agents", groups: [{ group: "working", count: 1, rows: [conductorRow] }], devices: [], interface_language: "en", color_theme: null } as unknown as ServerFrame);
  const settles = () => socket.sent.filter((message) => message.type === "settle_mission_net");
  try {
    await click('[data-phone-tab="missions"]');
    await click('[data-phone-mission="m-net"]');
    const card = () => container.querySelector('[data-phone-safety-net="present"]')!;
    expect(card().querySelector("[data-phone-safety-net-line]")?.textContent).toBe("Bot thread #86 heard first but it is still stuck");
    expect(card().querySelector("[data-phone-safety-net-chat]")).toBeNull();
    // The way out stands under the held rows.
    const parts = [...card().querySelectorAll<HTMLElement>("[data-phone-held-step], [data-mission-net-choice]")].map((part) => part.dataset.phoneHeldStep ?? part.dataset.missionNetChoice);
    expect(parts).toEqual(["a", "b", "hand_back"]);
    const handBack = () => card().querySelector<HTMLButtonElement>('[data-mission-net-choice="hand_back"]')!;
    await click('[data-mission-net-choice="hand_back"]');
    expect(settles()).toEqual([{ type: "settle_mission_net", request_id: expect.any(String), mission: "m-net", action: "hand_back", since_unix_ms: net.since_unix_ms }]);
    expect(handBack().disabled).toBe(true);
    // hided refused it: nothing reached the core, the card says why and its choices come back.
    await serve({ type: "mission_result", request_id: settles()[0]!.request_id as string, mission: "m-net", ok: false, reason: "gone" });
    expect(container.querySelector("[data-phone-safety-net-error]")?.textContent).toBe("This card has already changed.");
    expect(handBack().disabled).toBe(false);
    // A row's ⋯ offers what the core lists: b `resume` alone, a both.
    const open = async (key: string) => {
      await act(async () => card().querySelector(`[data-mission-held-more="${key}"]`)!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })));
      return [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')];
    };
    expect((await open("b")).map((item) => item.textContent)).toEqual(["Resume"]);
    await act(async () => document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })));
    const items = await open("a");
    expect(items.map((item) => item.textContent)).toEqual(["Resume", "Remove this step"]);
    // 이 단계 빼기 sends nothing on its first press and turns into its confirm words; closing the menu puts it back.
    await act(async () => items[1]!.click());
    expect(settles()).toHaveLength(1);
    expect(document.querySelector<HTMLElement>('[data-menu-item="drop"]')?.textContent).toBe("Confirm removal");
    await act(async () => document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })));
    const again = await open("a");
    expect(again.map((item) => item.textContent)).toEqual(["Resume", "Remove this step"]);
    // The second press sends `drop` with the row's node and since, once.
    await act(async () => again[1]!.click());
    await act(async () => document.querySelector<HTMLElement>('[data-menu-item="drop"]')!.click());
    expect(settles().slice(1)).toEqual([{ type: "settle_mission_net", request_id: expect.any(String), mission: "m-net", action: "drop", since_unix_ms: held[0]!.since_unix_ms, node: "a" }]);
    expect(container.querySelector("[data-phone-safety-net-error]")).toBeNull();
    // The same card again (hided answered and the core moved nothing yet): its choices stay off until the next card.
    expect(handBack().disabled).toBe(true);
    // The core's next card, with a's row gone, takes a press again: b's `resume` goes with its own node and since.
    await serve({ type: "missions", items: [{ ...offered, safety_net: { ...net, nodes: [held[1]!] } }, older], failed: false });
    expect([...card().querySelectorAll<HTMLElement>("[data-phone-held-step]")].map((row) => row.dataset.phoneHeldStep)).toEqual(["b"]);
    await act(async () => (await open("b"))[0]!.click());
    expect(settles().slice(2)).toEqual([{ type: "settle_mission_net", request_id: expect.any(String), mission: "m-net", action: "resume", since_unix_ms: held[1]!.since_unix_ms, node: "b" }]);
    await click('[data-phone-back="missions"]');
    await click('[data-phone-mission="m-old"]');
    expect(card().querySelector("[data-mission-net-choice]")).toBeNull();
    expect(card().querySelector("[data-mission-held-more]")).toBeNull();
    expect(card().querySelector("[data-phone-safety-net-line]")?.textContent).toBe("The Conductor has not settled them yet");
    expect(card().querySelector("[data-phone-safety-net-chat]")?.textContent).toBe("Chat");
  } finally {
    await unmount();
  }
});

// mission-144, verification finding: another press settled the net first, so hided refuses this one and the card leaves; the
// refusal stays on the mission detail in either order of hided's answer and the frame without the card.
it("keeps hided's refusal of a safety net press on the mission detail when the card leaves, in either order", async () => {
  const now = Date.now();
  const held = [{ key: "a", title: "Step a", reason: "warning_stopped" as const, pr: null, since_unix_ms: now - 43 * 60_000, choices: ["resume" as const] }];
  const net = { conductor_present: true, since_unix_ms: now - 43 * 60_000, nodes: held, choices: ["hand_back" as const] };
  const offered = mission("m-net", { nodes: [node("a", "working")], safety_net: net });
  const { container, click, serve, socket, unmount } = await connect([offered]);
  const settles = () => socket.sent.filter((message) => message.type === "settle_mission_net");
  const refusal = () => container.querySelector("[data-phone-safety-net-error]")?.textContent ?? null;
  try {
    await click('[data-phone-tab="missions"]');
    await click('[data-phone-mission="m-net"]');
    // The card leaves first, then hided's refusal comes.
    await click('[data-mission-net-choice="hand_back"]');
    await serve({ type: "missions", items: [{ ...offered, safety_net: null }], failed: false });
    expect(container.querySelector("[data-phone-safety-net]")).toBeNull();
    await serve({ type: "mission_result", request_id: settles()[0]!.request_id as string, mission: "m-net", ok: false, reason: "gone" });
    expect(refusal()).toBe("This card has already changed.");
    // The card stands again; the refusal comes first, then the card leaves, and the refusal stays.
    await serve({ type: "missions", items: [offered], failed: false });
    await click('[data-mission-net-choice="hand_back"]');
    expect(refusal()).toBeNull();
    await serve({ type: "mission_result", request_id: settles()[1]!.request_id as string, mission: "m-net", ok: false, reason: "gone" });
    await serve({ type: "missions", items: [{ ...offered, safety_net: null }], failed: false });
    expect(container.querySelector("[data-phone-safety-net]")).toBeNull();
    expect(refusal()).toBe("This card has already changed.");
  } finally {
    await unmount();
  }
});

// mission-144 E6 with E2: with no Conductor the phone's card says so and offers no way out of its own (지휘 다시 열기 is the Mac's),
// while each held row still offers what the core lists, sent as one `settle_mission_net` with its node.
it("offers each held row's listed choices on a card no Conductor holds, with no way out of its own", async () => {
  const now = Date.now();
  const held = [{ key: "a", title: "Step a", reason: "worker_ended" as const, pr: null, since_unix_ms: now - 25 * 60_000, choices: ["resume" as const, "drop" as const] }];
  const gone = mission("m-gone", { nodes: [node("a", "working")], conductor: { present: false, takes_answers: false, name: "Conductor", agent_kind: "claude", agent: null }, safety_net: { conductor_present: false, since_unix_ms: now - 25 * 60_000, nodes: held, choices: [] } });
  const { container, click, socket, unmount } = await connect([gone]);
  try {
    await click('[data-phone-tab="missions"]');
    await click('[data-phone-mission="m-gone"]');
    const card = container.querySelector('[data-phone-safety-net="absent"]')!;
    expect(card.querySelector("[data-phone-safety-net-head]")?.textContent).toBe("No Conductor conducts this mission · 1 stuck");
    expect(card.querySelector("[data-mission-net-choice]")).toBeNull();
    expect(card.querySelector("[data-phone-safety-net-chat]")).toBeNull();
    await act(async () => card.querySelector('[data-mission-held-more="a"]')!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })));
    await act(async () => [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')][0]!.click());
    expect(socket.sent.filter((message) => message.type === "settle_mission_net")).toEqual([{ type: "settle_mission_net", request_id: expect.any(String), mission: "m-gone", action: "resume", since_unix_ms: held[0]!.since_unix_ms, node: "a" }]);
  } finally {
    await unmount();
  }
});

// The Conductor's ruling (letter-62255): a press the core refuses because the card moved is answered on the phone by the card's
// next state, never by a refusal line; hided took it (ok), so the next card stands with its choices back and nothing else is said.
it("answers a press on a moved card with the next card, its choices back and no refusal line", async () => {
  const now = Date.now();
  const held = { key: "a", title: "Step a", reason: "worker_ended" as const, pr: null, since_unix_ms: now - 25 * 60_000, choices: ["resume" as const] };
  const net = { conductor_present: true, since_unix_ms: now - 25 * 60_000, nodes: [held], choices: ["hand_back" as const] };
  const offered = mission("m-net", { nodes: [node("a", "working")], safety_net: net });
  const { container, click, serve, socket, unmount } = await connect([offered]);
  const handBack = () => container.querySelector<HTMLButtonElement>('[data-mission-net-choice="hand_back"]')!;
  try {
    await click('[data-phone-tab="missions"]');
    await click('[data-phone-mission="m-net"]');
    await click('[data-mission-net-choice="hand_back"]');
    const sent = socket.sent.filter((message) => message.type === "settle_mission_net");
    await serve({ type: "mission_result", request_id: sent[0]!.request_id as string, mission: "m-net", ok: true, reason: null });
    expect(handBack().disabled).toBe(true);
    // The core refused it (the row moved on) and goes on: its next card has a new row since.
    await serve({ type: "missions", items: [{ ...offered, safety_net: { ...net, nodes: [{ ...held, since_unix_ms: now - 2 * 60_000 }] } }], failed: false });
    expect(handBack().disabled).toBe(false);
    expect(container.querySelector("[data-phone-safety-net-error]")).toBeNull();
  } finally {
    await unmount();
  }
});

it("answers a decision with one request once a marked choice is sent with 답하기, and the same answer again reuses that request id (PRD mission-human-gate B19)", async () => {
  const { container, click, answers, connection, unmount } = await connect([deciding()]);
  try {
    await click('[data-phone-tab="missions"]');
    await click('[data-phone-mission="m-turn"]');
    const page = container.querySelector('[data-phone-mission-page="m-turn"]')!;
    // The question, its reason and the recommended choice come first; the stopped step is held.
    expect(page.querySelector("[data-phone-question]")!.textContent).toBe("Merge now?");
    expect(page.querySelector("[data-phone-ask-recommended]")!.closest("label")!.textContent).toBe("MergeRecommended");
    expect(page.querySelector('[role="radio"][aria-checked="true"]'), "none is marked beforehand").toBeNull();
    expect(page.querySelector('[data-phone-step="b"][data-phone-step-turn]')).not.toBeNull();
    expect(stepOf(container, "b")).toMatchObject({ dot: "turn", line: "Needs you" });
    // The bar that stays over the steps says there is something to answer, once the title is out of sight.
    expect(page.querySelector("[data-phone-head-asks]")!.getAttribute("aria-label")).toBe("Decision needed");
    // The field for words of one's own is folded until it is asked for.
    expect(page.querySelector("[data-phone-answer-input]")!.closest("[inert]")).not.toBeNull();
    expect(container.querySelector(`${ON_VIEW} [data-phone-tabs]`)).toBeNull();

    // A press only marks the row; 답하기 sends it, and cannot before one is marked.
    expect(container.querySelector<HTMLButtonElement>("[data-phone-ask-send]")!.disabled).toBe(true);
    expect(container.querySelector("[data-phone-ask-send]")!.closest("[inert]")).not.toBeNull();
    await click('[data-phone-ask-choice="1"]');
    expect(answers()).toHaveLength(0);
    // Marked, not sent: 답하기 unfolds as the primary button.
    expect(container.querySelector("[data-phone-ask-send]")!.closest("[inert]")).toBeNull();
    expect(container.querySelector("[data-phone-ask-send]")!.className).toContain("bg-primary");
    await click("[data-phone-ask-send]");
    expect(answers()).toHaveLength(1);
    expect(answers()[0]).toMatchObject({ type: "answer_mission", mission: "m-turn", key: 4, option: 1 });
    expect(container.querySelector("[data-phone-decision]")!.getAttribute("data-phone-decision")).toBe("sending");
    expect(container.querySelector("[data-phone-ask-choice]")).toBeNull();

    // The page draws the core's state again after a while; the press that was never confirmed goes again under the same id.
    await act(async () => connection.settleMissionAnswer());
    await click('[data-phone-ask-choice="1"]');
    await click("[data-phone-ask-send]");
    expect(answers()).toHaveLength(2);
    expect(answers()[1]!.request_id).toBe(answers()[0]!.request_id);
  } finally {
    await unmount();
  }
});

it("sends another mission's answer while the first one's accepted answer is still waiting for the core's frame", async () => {
  const { container, click, serve, answers, unmount } = await connect([deciding(), deciding({ id: "m-other", title: "Mission other" })]);
  try {
    await click('[data-phone-tab="missions"]');
    await click('[data-phone-mission="m-turn"]');
    await click('[data-phone-ask-choice="1"]');
    await click("[data-phone-ask-send]");
    expect(answers()).toHaveLength(1);
    await serve({ type: "mission_result", request_id: answers()[0]!.request_id as string, mission: "m-turn", ok: true, reason: null });

    // Leave the page before the core's frame lands, then answer the other mission.
    await click('[data-phone-back="missions"]');
    await click('[data-phone-mission="m-other"]');
    await click('[data-phone-ask-choice="2"]');
    await click("[data-phone-ask-send]");
    expect(answers()).toHaveLength(2);
    expect(answers()[1]).toMatchObject({ mission: "m-other", key: 4, option: 2 });
    expect(container.querySelector('[data-phone-mission-page="m-other"] [data-phone-decision]')!.getAttribute("data-phone-decision")).toBe("sending");
  } finally {
    await unmount();
  }
});

// One page per answer: each draws the whole phone app, which is the test's cost, so two in one test would share one budget.
it.each([
  ["waiting", ["sent", null, "Merge · Sent · Conductor is working"]],
  ["unconfirmed", ["turn", "turn", "Merge now?"]],
] as const)("folds an answered decision to one line until its delivery is unconfirmed, which brings the question back (B3, %s)", async (state, tone) => {
  const { container, click, unmount } = await connect([deciding({ answer: { key: 4, text: "Merge", option: 1, state, hold: "working" } })]);
  try {
    await click('[data-phone-tab="missions"]');
    await click('[data-phone-mission="m-turn"]');
    // What is on its way asks nothing: neither the bar nor the step it stopped.
    expect([container.querySelector("[data-phone-head-asks]") !== null, stepOf(container, "b").turn]).toEqual([state === "unconfirmed", state === "unconfirmed"]);
    const card = container.querySelector<HTMLElement>("[data-phone-decision]")!;
    expect([card.getAttribute("data-phone-decision-tone"), card.querySelector("[data-mark]")?.getAttribute("data-mark") ?? null, (card.querySelector("[data-phone-question]") ?? card).textContent]).toEqual(tone);
  } finally {
    await unmount();
  }
});

// The answer's hold crosses under a name of its own (`held_as`), which the 1.5.2 app never reads.
it("says of an answer given to a stopped mission that it goes when the mission does", async () => {
  const answer = { key: 4, text: "Merge", option: 1, state: "waiting" as const, held_as: "halted" as const };
  const { container, click, unmount } = await connect([deciding({ answer })]);
  try {
    await click('[data-phone-tab="missions"]');
    await click('[data-phone-mission="m-turn"]');
    const map = container.querySelector('[data-phone-mission-map-toggle="map"]');
    if (map) await click('[data-phone-mission-map-toggle="map"]');
    await click("[data-phone-decision]");
    expect(container.querySelector("[data-phone-answer-sent]")?.textContent).toContain("Goes when the mission goes on");
  } finally {
    await unmount();
  }
});

it("keeps the written answer when it is refused, shows why in words, and sends it again as a new request", async () => {
  const { container, click, serve, answers, store, unmount } = await connect([deciding()]);
  try {
    await click('[data-phone-tab="missions"]');
    await click('[data-phone-mission="m-turn"]');
    await click("[data-phone-answer-own]");
    const input = container.querySelector<HTMLInputElement>("[data-phone-answer-input]")!;
    expect([document.activeElement === input, input.closest("[inert]")]).toEqual([true, null]);
    await typeInto(input, "  merge after lunch ");
    await click("[data-phone-answer-send]");
    expect(answers()[0]).toMatchObject({ mission: "m-turn", key: 4, text: "merge after lunch" });
    expect(answers()[0]).not.toHaveProperty("option");

    await serve({ type: "mission_result", request_id: answers()[0]!.request_id as string, mission: "m-turn", ok: false, reason: "gone" });
    expect(container.querySelector("[data-phone-answer-error]")!.textContent).toContain("no longer open");
    const kept = container.querySelector<HTMLInputElement>("[data-phone-answer-input]")!;
    expect([kept.value, kept.closest("[inert]")], "back with the question, open on what was written").toEqual(["  merge after lunch ", null]);

    // Nothing reached the Conductor, so pressing again is a new request, not a repeat.
    await click("[data-phone-answer-send]");
    expect(answers()).toHaveLength(2);
    expect(answers()[1]!.request_id).not.toBe(answers()[0]!.request_id);
    await serve({ type: "mission_result", request_id: answers()[1]!.request_id as string, mission: "m-turn", ok: true, reason: null });
    // Taken, the card is one line of what was sent, and nothing of the draft is left.
    expect(container.querySelector("[data-phone-decision]")!.textContent).toMatch(/^merge after lunch/);
    expect(store.usePhone.getState().missionDrafts).toEqual({});
  } finally {
    await unmount();
  }
});

it("shows the desktop's reason and presses nothing when the Conductor is gone or the Mac is out of reach", async () => {
  const { container, click, answers, unmount } = await connect([deciding({ conductor: { present: false, takes_answers: true, name: "Conductor", agent_kind: "claude", agent: null } })]);
  try {
    await click('[data-phone-tab="missions"]');
    await click('[data-phone-mission="m-turn"]');
    expect(container.querySelector('[data-phone-answer-reason="no_conductor"]')!.textContent).toBe("No Conductor");
    const options = [...container.querySelectorAll<HTMLButtonElement>("[data-phone-ask-choice]")];
    expect(options).toHaveLength(2);
    expect(options.every((option) => option.disabled)).toBe(true);
    expect(container.querySelector<HTMLInputElement>("[data-phone-answer-input]")!.disabled).toBe(true);
    expect(container.querySelector<HTMLButtonElement>("[data-phone-answer-send]")!.disabled).toBe(true);
    await click("[data-phone-ask-choice]");
    expect(answers()).toHaveLength(0);
  } finally {
    await unmount();
  }
  const out = await connect([deciding()]);
  try {
    await out.click('[data-phone-tab="missions"]');
    await out.click('[data-phone-mission="m-turn"]');
    await act(async () => out.store.patch({ connected: false, away: "unreachable" }));
    expect(out.container.querySelector("[data-phone-unreachable]")).not.toBeNull();
    expect([...out.container.querySelectorAll<HTMLButtonElement>("[data-phone-ask-choice]")].every((option) => option.disabled)).toBe(true);
    expect(out.container.querySelector<HTMLInputElement>("[data-phone-answer-input]")!.disabled).toBe(true);
  } finally {
    await out.unmount();
  }
});

it("lists the decision's Views, opening one from its agent's 볼 것, and with none asks for material once and says so from the core's frame", async () => {
  const look = deciding({
    decision_views: [
      { device_id: "local", display_id: "d1", view: "v1", kind: "browser", label: "compare.html", unseen: true, by: "conductor", pane_id: "p-conductor" },
      { device_id: "local", display_id: "d2", view: "v2", kind: "file", label: "notes.md", by: "worker" },
      { device_id: "local", display_id: "d3", view: "v3", kind: "file", label: "old.md", closed: true, by: "conductor" },
    ],
  });
  const { container, click, serve, socket, unmount } = await connect([look]);
  try {
    await click('[data-phone-tab="missions"]');
    await click('[data-phone-mission="m-turn"]');
    const rows = [...container.querySelectorAll<HTMLElement>("[data-phone-decision-view]")];
    expect(rows.map((row) => row.textContent)).toEqual([expect.stringContaining("compare.html"), expect.stringContaining("notes.md"), expect.stringContaining("old.md")]);
    // A row whose opener's agent is closed presses nothing; with Views there is nothing to ask for.
    expect(rows[1]!.tagName).not.toBe("BUTTON");
    // A View closed since the decision linked it stays, marked closed; with its agent closed too it presses nothing (PRD mission-human-gate B20).
    expect(rows[2]!.tagName).not.toBe("BUTTON");
    expect(rows[2]!.textContent).toContain("Closed");
    expect(container.querySelector("[data-phone-material]")).toBeNull();

    await serve({ type: "missions", items: [deciding()], failed: false });
    const asks = () => socket.sent.filter((message) => message.type === "ask_mission_material");
    await click('[data-phone-material="ask"]');
    expect(asks()).toEqual([expect.objectContaining({ mission: "m-turn", key: 4 })]);
    // A refusal is told in the material's own words and the press stays.
    await serve({ type: "mission_result", request_id: asks()[0]!.request_id as string, mission: "m-turn", ok: false, reason: "gone" });
    expect(container.querySelector("[data-phone-answer-error]")!.textContent).toBe("This is no longer open to check.");
    expect(container.querySelector('[data-phone-material="ask"]')).not.toBeNull();

    await serve({ type: "missions", items: [deciding({ question: { ...deciding().question!, material_asked: true } })], failed: false });
    expect(container.querySelector('[data-phone-material="asked"]')).not.toBeNull();
    expect(container.querySelector('[data-phone-material="ask"]')).toBeNull();
  } finally {
    await unmount();
  }
});

it("opens a closed View on the Mac first, then its agent's 볼 것 lists it; a refusal or a question that moved on says so (PRD mission-human-gate B20)", async () => {
  const row = { device_id: "local", display_id: "d3", view: "v3", kind: "file", label: "old.md", by: "conductor" as const, pane_id: "w1:p1" };
  const { container, click, serve, socket, unmount } = await connect([deciding({ decision_views: [{ ...row, closed: true }] })]);
  const reopens = () => socket.sent.filter((message) => message.type === "reopen_mission_view");
  try {
    await click('[data-phone-tab="missions"]');
    await click('[data-phone-mission="m-turn"]');
    await click('[data-phone-decision-view="d3"]');
    expect(reopens()).toEqual([expect.objectContaining({ mission: "m-turn", key: 4, view: "v3" })]);
    const requestId = reopens()[0]!.request_id as string;
    await serve({ type: "mission_result", request_id: requestId, mission: "m-turn", ok: true, reason: null });
    // Accepted, the press waits for the row, and a second press sends nothing.
    expect(container.querySelector("[data-phone-decision-view-opening]")).not.toBeNull();
    await click('[data-phone-decision-view="d3"]');
    expect(reopens()).toHaveLength(1);
    // The row open again opens the agent's 볼 것, where the View is listed.
    await serve({ type: "missions", items: [deciding({ decision_views: [{ ...row, display_id: "d11", reopens: [{ request_id: requestId }] }] })], failed: false });
    await serve({ type: "agents", groups: [{ group: "needs_you", count: 1, rows: [{ kind: "agent", device_id: "local", pane_id: "w1:p1", root_pane_id: "w1:p1", group: "needs_you", mark: "look", wait: null, descendants_working: 0, agent_kind: "claude", title: "Conductor", place: null, device_label: null, changed_at_unix_ms: null, line: null, status_code: "idle", demand: "none", emphasized: true, holds_notification: false }] }], devices: [], interface_language: "en", color_theme: null });
    expect(socket.sent.filter((message) => message.type === "open").at(-1)).toMatchObject({ device_id: "local", pane_id: "w1:p1" });
    await serve({ type: "looks", device_id: "local", pane_id: "w1:p1", views: [{ id: "d11", kind: "doc", name: "old.md", unseen: false, at: 1 }], omitted: 0 });
    expect(container.querySelector('[data-phone-view="looks"]')!.getAttribute("data-state")).toBe("active");
    expect(container.querySelector('[data-phone-look="d11"]')).not.toBeNull();
  } finally {
    await unmount();
  }

  const refused = await connect([deciding({ decision_views: [{ ...row, closed: true }] })]);
  const asked = () => refused.socket.sent.filter((message) => message.type === "reopen_mission_view");
  try {
    await refused.click('[data-phone-tab="missions"]');
    await refused.click('[data-phone-mission="m-turn"]');
    await refused.click('[data-phone-decision-view="d3"]');
    const first = asked()[0]!.request_id as string;
    // Another phone's press of the same row refused first leaves this one waiting, until its own is refused too.
    await refused.serve({ type: "missions", items: [deciding({ decision_views: [{ ...row, closed: true, reopens: [{ request_id: "other-phone", refused: true }, { request_id: first }] }] })], failed: false });
    expect(refused.container.querySelector("[data-phone-decision-view-opening]")).not.toBeNull();
    expect(refused.container.querySelector("[data-phone-answer-error]")).toBeNull();
    await refused.serve({ type: "missions", items: [deciding({ decision_views: [{ ...row, closed: true, reopens: [{ request_id: "other-phone", refused: true }, { request_id: first, refused: true }] }] })], failed: false });
    expect(refused.container.querySelector("[data-phone-answer-error]")!.textContent).toBe("It couldn't be opened again on your Mac.");
    expect(refused.container.querySelector("[data-phone-decision-view-opening]")).toBeNull();
    // Pressed again while the question moves on, the press ends on that.
    await refused.click('[data-phone-decision-view="d3"]');
    expect(asked()).toHaveLength(2);
    await refused.serve({ type: "missions", items: [deciding({ question: { ...deciding().question!, key: 5 } })], failed: false });
    expect(refused.container.querySelector("[data-phone-answer-error]")!.textContent).toBe("This is no longer open to check.");
    // A press the core never answers for ends once the phone's wait is over.
    await refused.serve({ type: "missions", items: [deciding({ decision_views: [{ ...row, closed: true }] })], failed: false });
    vi.useFakeTimers();
    try {
      await refused.click('[data-phone-decision-view="d3"]');
      expect(refused.container.querySelector("[data-phone-decision-view-opening]")).not.toBeNull();
      await act(async () => vi.advanceTimersByTime(30_000));
      expect(refused.container.querySelector("[data-phone-decision-view-opening]")).toBeNull();
      expect(refused.container.querySelector("[data-phone-answer-error]")!.textContent).toBe("It couldn't be opened again on your Mac.");
    } finally {
      vi.useRealTimers();
    }
  } finally {
    await refused.unmount();
  }
});

it("lists a decision's first three Views and folds the rest behind +N, as the desktop's card does", async () => {
  const views = [1, 2, 3, 4, 5].map((n) => ({ device_id: "local", display_id: `d${n}`, view: `v${n}`, kind: "file" as const, label: `view-${n}.md`, by: "conductor" as const, pane_id: "p-conductor" }));
  const { container, click, unmount } = await connect([deciding({ decision_views: views })]);
  try {
    await click('[data-phone-tab="missions"]');
    await click('[data-phone-mission="m-turn"]');
    const listed = () => [...container.querySelectorAll("[data-phone-decision-view]")].map((row) => row.getAttribute("data-phone-decision-view"));
    expect(listed()).toEqual(["d1", "d2", "d3"]);
    await click("[data-phone-decision-views-more]");
    expect(listed()).toEqual(["d1", "d2", "d3", "d4", "d5"]);
    expect(container.querySelector("[data-phone-decision-views-more]")).toBeNull();
  } finally {
    await unmount();
  }
});

it("lists every step in the plan's order with none over one it waits on, says what each waits on, and draws no line to one nothing joins", async () => {
  const { container, click, unmount } = await connect([mission("m-flow", { nodes: [
    node("d", "planned", { depends_on: ["a", "b", "c:c1"], agent_runtime: null }),
    node("c", "working", { depends_on: ["a"] }),
    node("b", "working", { depends_on: ["a"], pr: 7 }),
    node("a", "done", { pr: 6, pr_state: "merged" }),
    node("alone", "planned"),
  ] })]);
  try {
    await click('[data-phone-tab="missions"]');
    await click('[data-phone-mission="m-flow"]');
    expect([...container.querySelectorAll<HTMLElement>("ul[data-phone-mission-steps] > li [data-phone-step]")].map((row) => row.dataset.phoneStep)).toEqual(["a", "c", "b", "d", "alone"]);
    expect(stepOf(container, "a")).toMatchObject({ dot: "done", pr: "#6", line: "Merged" });
    expect(stepOf(container, "b")).toMatchObject({ dot: "working", pr: "#7" });
    // At work, it waits on nothing any more: what it came after, said so.
    expect(stepOf(container, "b").name).toContain("After: Step a");
    expect(stepOf(container, "d")).toMatchObject({ dot: "ahead", pr: null, line: null });
    // Every step it waits on, the one whose line is left out since the others lead there too.
    expect(stepOf(container, "d").name).toContain("Waits on: Step a, Step b, Step c");
    // A planned step's name says how it will go (PRD mission-destination D-55, B59).
    expect(stepOf(container, "d").name).toContain("Where it goes: PR");
    const lines = (key: string) => container.querySelector(`[data-phone-step="${key}"]`)!.closest("li")!.querySelector("[data-phone-flow]")!.childElementCount;
    expect([lines("a") > 0, lines("d") > 0, lines("alone")]).toEqual([true, true, 0]);
    expect(stepOf(container, "alone").name).not.toContain("Waits on");
  } finally { await unmount(); }
});

it("draws a mission's bar the same on its row and at its page's head: the steps' own order, the step a question stopped in the operator's colour", async () => {
  const one = deciding({ nodes: [node("a", "done"), node("b", "working", { depends_on: ["a"] }), node("c", "done"), node("d", "dropped")] });
  const { container, click, unmount } = await connect([one]);
  try {
    await click('[data-phone-tab="missions"]');
    const cells = (within: string) => container.querySelector(`${within} [data-progress-cells]`)?.getAttribute("data-progress-cells");
    expect(cells('[data-phone-mission="m-turn"]')).toBe("done hold done");
    await click('[data-phone-mission="m-turn"]');
    expect(cells('[data-phone-mission-page="m-turn"]')).toBe("done hold done");
  } finally { await unmount(); }
});

it("keeps empty, completed and long missions readable without a rail fold", async () => {
  const nodes = Array.from({ length: 18 }, (_, i) => node(`n${i}`, i < 6 ? "done" : i < 9 ? "working" : "planned", { depends_on: i < 3 ? [] : [`n${i - 3}`] }));
  const { container, click, serve, unmount } = await connect([mission("long", { nodes })]);
  try {
    await click('[data-phone-tab="missions"]');
    await click('[data-phone-mission="long"]');
    expect(container.querySelectorAll("[data-phone-step]")).toHaveLength(18);
    await serve({ type: "missions", items: [mission("long", { status: "done", nodes: nodes.map((node) => ({ ...node, status: "done" })) })], failed: false });
    expect(container.querySelectorAll('[data-phone-step-dot="done"]')).toHaveLength(18);
    // The head says a mission is finished once, by its count; a cancelled one says so before it.
    const line = () => container.querySelector("[data-phone-head-line]")!.textContent;
    expect(line()).toBe("All 18 steps done");
    await serve({ type: "missions", items: [mission("long", { status: "cancelled", nodes })], failed: false });
    expect(line()).toBe("Cancelled · 6 of 18 steps done");
    await serve({ type: "missions", items: [mission("long")], failed: false });
    expect(container.querySelector("[data-phone-mission-empty]")?.textContent).toContain("Planning");
    expect(container.querySelector("[data-phone-mission-steps]")).toBeNull();
  } finally { await unmount(); }
});

const requestRef = (number: number) => ({ repository: { host: "gitlab", authority: "gitlab.com", path: "acme/app" }, number, key: `gitlab.com/acme/app#${number}`, label: `!${number}`, url: `https://gitlab.com/acme/app/-/merge_requests/${number}`, checks_url: "", files_url: "" });

// F1: a settled most-recent PR must not replace an earlier open PR in the phone's merge turn. The missions list names the open ones; the
// step says it is the operator's to merge and names its newest pull request (PRD mission-destination D-52, D-53).
it.each(["#", "!"])("names only open %s requests in the phone merge turn, newest first with the additional count", async (prefix) => {
  const pr_reference = prefix === "!" ? requestRef(37) : null;
  const db = (prs: number[]) => node("db", "done", { pr: 37, pr_reference, pr_state: "merged", merge: { by: "operator", state: "due", why: "DB review", prs }, landing: { state: "left", action: "merge" } });
  const items = [[31, 33], [31]].map((prs, index) => mission(`merge-${index}`, { nodes: [db(prs)], landing_order: ["db"] }));
  const { container, click, unmount } = await connect(items);
  try {
    await click('[data-phone-tab="missions"]');
    expect(container.querySelector('[data-phone-mission="merge-0"] [data-phone-mission-line]')?.textContent).toBe(`Yours to merge · ${prefix}33 +1`);
    expect(container.querySelector('[data-phone-mission="merge-1"] [data-phone-mission-line]')?.textContent).toBe(`Yours to merge · ${prefix}31`);
    for (const index of [0, 1]) {
      await click(`[data-phone-mission="merge-${index}"]`);
      expect(stepOf(container, "db")).toMatchObject({ dot: "turn", line: "Yours to merge · Needs you", pr: `${prefix}37` });
      await click('[data-phone-back="missions"]');
    }
  } finally { await unmount(); }
});

/** A step's row: what its dot says, its one line, its pull request, whether it is the operator's turn, and what its accessible name says. */
const stepOf = (container: HTMLElement, key: string) => {
  const row = container.querySelector<HTMLElement>(`[data-phone-step="${key}"]`)!;
  return {
    dot: row.closest("li")!.querySelector<HTMLElement>("[data-phone-step-dot]")!.dataset.phoneStepDot,
    line: row.querySelector("[data-phone-step-line]")?.textContent ?? null,
    pr: row.querySelector<HTMLElement>("[data-phone-step-pr]")?.dataset.phoneStepPr ?? null,
    turn: row.hasAttribute("data-phone-step-turn"),
    name: row.getAttribute("aria-label") ?? "",
  };
};

// What the row leaves out, the worker's model, its steps and its checkers, is in its name; a checker at work is what its line says.
it("names a step's model, time, steps and checkers in its accessible name, and says a checker at work and a failed verdict in its line", async () => {
  // The page counts whole minutes on the page's clock, which a run near a minute's end would move between the start's stamp and the reading.
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date("2026-12-02T10:00:30Z"));
  const reviewer = { device_id: "local", pane_id: "w1:p7" };
  const page = mission("m-card", { nodes: [
    node("api", "working", {
      run: { from: "launch", agent: "claude", model: "Sonnet 5.5" }, started_at_unix_ms: Date.parse("2026-12-02T10:00:00Z") - 42 * 60_000,
      step_bar: { source: "worker", tones: ["done", "working", "plan"], now: "Wire the route" },
      checkers: [{ kind: "review", agent: "codex", state: "pass", bound: true, row: reviewer }, { kind: "verify", agent: "claude", state: "open", bound: true }],
    }),
    node("plan", "planned", { run: { from: "plan", agent: "claude", model: "opus" }, step_bar: { source: "plan", tones: ["plan", "plan"] } }),
    node("audit", "done", { run: null, kind: "general", preset: "verify", delivery: null, verdict: "fail", checks: { passed: 3, total: 4 }, started_at_unix_ms: 1_000, finished_at_unix_ms: 1_000 + 90 * 60_000 }),
    node("auto", "planned", { run: { from: "plan", agent: "codex" } }),
    node("bare", "working", { run: { from: "launch", agent: "codex" } }),
  ] });
  const { container, click, unmount } = await connect([page]);
  try {
    await click('[data-phone-tab="missions"]');
    await click('[data-phone-mission="m-card"]');
    expect(stepOf(container, "api")).toMatchObject({ dot: "working", line: "verifying" });
    expect(stepOf(container, "api").name).toContain("Claude Code Sonnet 5.5 · 42m so far · Task steps 1/3 · Now Wire the route");
    expect(stepOf(container, "api").name).toMatch(/Code review Codex passed · Verification Claude Code verifying$/);
    // Not started yet: the plan's model marked planned, and the Conductor's steps with no time.
    expect(stepOf(container, "plan").name).toContain("Claude Code opus (planned) · 2 planned steps");
    expect(stepOf(container, "plan")).toMatchObject({ dot: "ahead", line: null });
    // A launch that named no model ran the agent's own default.
    expect(stepOf(container, "bare").name).toContain("Codex Default");
    // Finished with no launch proved, it names no worker: the plan is not what ran. Its verdict is its line, in the failed colour, and how long it took.
    expect(stepOf(container, "audit")).toMatchObject({ dot: "failed", line: "Failed 3/4 · 1h" });
    expect(stepOf(container, "audit").name).toMatch(/took 1h · .*Failed 3\/4$/);
  } finally {
    await unmount();
    vi.useRealTimers();
  }
});

// PRD mission-destination D-51-D-55, B54-B59: the row draws the pull request and the turn; where the work goes, a
// general step's preset and a wait's condition are the desktop's words in its line or its name. The head names where results go.
it("draws each step's pull request and turn from the Mac's fields, and says where it goes in its name", async () => {
  const merge = (state: "ahead" | "due", pr: number) => ({ merge: { by: "operator" as const, why: "DB review", state, prs: [pr] } });
  const { container, click, unmount } = await connect([mission("m-dest", { destination: "feat/login", nodes: [
    node("ui", "working", { pr: 31, pr_state: "mergeable", pr_base: "feat/login", pr_more: 1, merge: { by: "conductor", state: "ahead", prs: [30, 31] } }),
    node("db", "working", { pr: 33, pr_state: "pending", pr_base: "feat/login", ...merge("ahead", 33) }),
    node("api", "done", { pr: 34, pr_state: "mergeable", pr_base: "feat/login", ...merge("due", 34), landing: { state: "left", action: "merge" } }),
    node("stack", "working", { pr: 35, pr_state: "failed", base_pr: 31, pr_base: "feat/ui" }),
    node("docs", "done", { delivery: "direct", landing: { state: "landed", proof: { by: "in_main", commit: "abc" } } }),
    node("sdk", "working", { kind: "wait", delivery: null, worker_agent: null, external_pr: 77, external_base: "main", external_state: "mergeable" }),
    node("lib", "working", { kind: "wait", delivery: null, worker_agent: null, external_branch: "feat/lib", external_base: "feat/login" }),
    node("look", "done", { kind: "general", preset: "research", delivery: null, worker_agent: "codex" }),
    node("check", "working", { kind: "general", preset: "verify", delivery: null }),
    node("tidy", "planned", { delivery: "direct" }),
    node("ship", "planned", { kind: "general", preset: "deploy", delivery: null, worker_agent: null, depends_on: ["docs"], gate: { state: "open", look: "Fine to ship", when: "start", ask: 2, since_unix_ms: 1, long_wait_at_unix_ms: null, via: null, said: null } }),
    node("store", "planned", { kind: "general", preset: "deploy", delivery: null, worker_agent: null, depends_on: ["db"], gate: { state: "ahead", look: "Fine to submit", when: "start", ask: null, since_unix_ms: null, long_wait_at_unix_ms: null, via: null, said: null } }),
    node("copy", "done", { kind: "general", delivery: null }),
    node("shipped", "working", { kind: "general", preset: "deploy", delivery: null, gate: { state: "passed", look: "Fine to ship", when: "start", ask: null, since_unix_ms: null, long_wait_at_unix_ms: null, via: "phone", said: null } }),
  ] })]);
  try {
    await click('[data-phone-tab="missions"]');
    await click('[data-phone-mission="m-dest"]');
    expect(container.querySelector("[data-mission-destination]")?.textContent).toBe("into feat/login");
    // A ready pull request the Conductor merges: the newest number and the others' count.
    expect(stepOf(container, "ui")).toMatchObject({ dot: "working", pr: "#31 +1", turn: false });
    expect(stepOf(container, "ui").name).toContain("Where it goes: #31 +1 → feat/login · Mergeable");
    // The plan gives the operator this merge: no turn yet.
    expect(stepOf(container, "db")).toMatchObject({ dot: "working", turn: false });
    // Once the core says it is theirs, the row says so, in place of `✓`.
    expect(stepOf(container, "api")).toMatchObject({ dot: "turn", line: "Yours to merge · Needs you" });
    expect(stepOf(container, "api").name).toContain("Where it goes: #34 → feat/login · Mergeable · You merge it · Yours to merge");
    // Stacked on another pull request, it goes into that one (D-57).
    expect(stepOf(container, "stack").name).toContain("Where it goes: #35 → PR 31");
    expect(stepOf(container, "docs")).toMatchObject({ pr: null, dot: "done" });
    expect(stepOf(container, "docs").name).toContain("→ feat/login");
    // A waiting step has no worker and says what it waits for in one sentence (PRD core-wait D-15).
    expect(stepOf(container, "sdk")).toMatchObject({ dot: "ahead", pr: null, line: "if #77 merges" });
    expect(stepOf(container, "sdk").name).toContain("if #77 merges");
    expect(stepOf(container, "lib").name).toContain("if feat/lib lands in feat/login");
    // A general step from a Mac that sends no result line or verdict is named by its preset, done or not (PRD node-presets B10).
    expect(stepOf(container, "look").name).toContain(" · Research");
    expect(stepOf(container, "check").name).toMatch(/Verify$/);
    expect(stepOf(container, "copy").name).toContain(" · General");
    // A deploy step's start gate is the operator's turn once it asks, and nothing on the row before (B3, B10).
    expect(stepOf(container, "store")).toMatchObject({ dot: "ahead", line: null });
    expect(stepOf(container, "store").name).toContain("Fine to submit");
    expect(stepOf(container, "ship")).toMatchObject({ dot: "turn", line: "Fine to ship · Needs you" });
    // Once passed, a start gate leaves the row's name too (D-09).
    expect(stepOf(container, "shipped").name).not.toContain("Fine to ship");
    // A planned step says how it will go.
    expect(stepOf(container, "tidy").name).toContain("No PR → feat/login");
    // From a Mac before the model, the times, the steps and the checkers: the worker's name alone.
    expect(stepOf(container, "ui").name).toMatch(/^Step ui · In progress · Working · Claude Code · Where it goes/);
  } finally { await unmount(); }
});

// PRD mission-multi-repo D-18, B-7, B-27: a mission whose steps work in two repositories names each step's repository on its row's
// pull request and in its name and the head's destinations, and keeps the two `#12`s apart: a step stacked on `#12` takes the
// state of its own repository's `#12`. One whose steps work in one repository names none (the tests above).
it("names each step's repository on a mission that works in two, and keeps two repositories' #12 apart", async () => {
  const page = mission("m-repos", { destination: "main", repos: [{ key: "shop", label: "shop" }, { key: "be-a", label: "be-a", destination: "main" }, { key: "fe-a", label: "fe-a", destination: "develop" }, { key: "be-b", label: "be-b", destination: "develop" }], nodes: [
    node("login", "working", { repos: ["fe-a"], pr: 12, pr_state: "pending" }),
    node("api", "done", { repos: ["be-a"], pr: 12, pr_state: "merged", pr_base: "main", landing: { state: "landed", proof: { by: "merged" } } }),
    // Stacked on be-a's #12 and waiting on fe-a's login too: only the edge from be-a's #12 is the stack (B-27).
    node("token", "working", { repos: ["be-a"], depends_on: ["api", "login"], pr: 13, pr_state: "failed", base_pr: 12, pr_base: "m160/api" }),
    // A waiting step on fe-a's #12 names its repository (B-7).
    node("watch", "working", { kind: "wait", delivery: null, worker_agent: null, repos: ["fe-a"], wait_target: { pr: 12 }, external_pr: 12, external_base: "develop", external_state: "pending" }),
    // be-b's #12 is the operator's to merge: the list's merge turn names its repository.
    node("pay", "done", { repos: ["be-b"], pr: 12, pr_state: "mergeable", merge: { by: "operator", state: "due", prs: [12], pulls: [{ repo: "be-b", number: 12 }] }, landing: { state: "left", action: "merge" } }),
  ], landing_order: ["pay"] });
  const { container, click, unmount } = await connect([page]);
  try {
    await click('[data-phone-tab="missions"]');
    expect(container.querySelector('[data-phone-mission="m-repos"] [data-phone-mission-line]')?.textContent).toBe("Yours to merge · be-b #12");
    await click('[data-phone-mission="m-repos"]');
    const chip = (key: string) => container.querySelector(`[data-phone-step="${key}"] [data-phone-step-pr]`)?.getAttribute("data-phone-step-pr");
    expect([chip("login"), chip("api"), chip("token")]).toEqual(["fe-a #12", "be-a #12", "be-a #13"]);
    // A finished step's line names where it went; its repository is its pull request's.
    expect(container.querySelector('[data-phone-step="api"] [data-phone-step-line]')?.textContent).toBe("Merged");
    // The head names each repository's destination by its name, as the frame's table carries it.
    expect([...container.querySelectorAll<HTMLElement>("[data-mission-destination]")].map((tag) => [tag.dataset.missionDestinationRepo, tag.textContent])).toEqual([["fe-a", "fe-a→develop"], ["be-a", "be-a→main"], ["be-b", "be-b→develop"]]);
    expect(stepOf(container, "api").name).toContain("Where it goes: be-a #12 → main");
    // Before GitHub names its base, its line goes to its own repository's destination.
    expect(stepOf(container, "login").name).toContain("Where it goes: fe-a #12 → develop");
    // Stacked on be-a's #12, not on fe-a's #12 (B-27).
    expect(stepOf(container, "token").name).toContain("Where it goes: be-a #13 → PR 12");
    expect(stepOf(container, "watch").name).toContain("if fe-a #12 merges");
  } finally { await unmount(); }
});

// D1: a gitlab.com step names each merge request as its host does, from the references the Mac carries: its own, the one it is stacked
// on and the one a waiting step waits on or whose CI it waits on; a GitHub step's words are the test's above, and a Mac before
// references reads `#n` (the test below).
it("writes a gitlab.com step's merge requests `!n` from the references the Mac carries", async () => {
  const { container, click, unmount } = await connect([mission("m-gl", { destination: "main", nodes: [
    node("guard", "working", { pr: 45, pr_state: "pending", pr_reference: requestRef(45), base_pr: 40, base_reference: requestRef(40) }),
    node("moved", "working", { kind: "wait", delivery: null, worker_agent: null, wait_target: { pr: 44 }, external_pr: 44, external_reference: requestRef(44), external_base: "main", external_state: "pending" }),
    node("checks", "working", { kind: "wait", delivery: null, worker_agent: null, wait_target: { ci: 46 }, external_reference: requestRef(46) }),
  ] })]);
  try {
    await click('[data-phone-tab="missions"]');
    await click('[data-phone-mission="m-gl"]');
    expect(stepOf(container, "guard").pr).toBe("!45");
    expect(stepOf(container, "guard").name).toContain("Where it goes: !45 → MR 40");
    expect(stepOf(container, "moved").name).toContain("if !44 merges");
    expect(stepOf(container, "checks").name).toContain("if !46 CI passes");
  } finally { await unmount(); }
});

// B17, B60: a Mac before destinations sends none of the new fields, so the row says the same with no branch, base or destination
// it was not sent, the line stopping before `→`; the head names nothing, nor for a mission whose steps land nowhere.
it("names no branch or destination it was not sent, and tags no mission whose steps land nowhere", async () => {
  const { container, click, unmount } = await connect([
    mission("m-old", { nodes: [
      node("db", "done", { pr: 33, pr_state: "mergeable", merge: { by: "operator", state: "due", why: "DB review", prs: [33] }, landing: { state: "left", action: "merge" } }),
      node("docs", "working", { delivery: "direct" }),
      node("sdk", "working", { kind: "wait", delivery: null, pr: 77 }),
      node("ext", "working", { kind: "wait", delivery: null }),
      node("top", "working", { pr: 40, pr_state: "pending", base_pr: 39 }),
    ] }),
    mission("m-look", { destination: "feat/login", nodes: [node("look", "working", { kind: "general", preset: "research", delivery: null }), node("check", "planned", { kind: "general", preset: "verify", delivery: null })] }),
  ]);
  try {
    await click('[data-phone-tab="missions"]');
    await click('[data-phone-mission="m-old"]');
    expect(container.querySelector("[data-mission-destination]")).toBeNull();
    // Its merge is still the operator's, with nowhere to go.
    expect(stepOf(container, "db")).toMatchObject({ dot: "turn", pr: "#33" });
    expect(stepOf(container, "db").name).not.toContain("→");
    expect(stepOf(container, "docs").name).toMatch(/Where it goes: No PR$/);
    // A waiting step whose watch was not sent still names the pull request the frame carries, and one with nothing it watches names nothing.
    expect(stepOf(container, "sdk").name).toContain("if #77 merges");
    expect(stepOf(container, "ext").name).not.toContain("if ");
    await click('[data-phone-back="missions"]');
    await click('[data-phone-mission="m-look"]');
    expect(container.querySelector("[data-mission-destination]")).toBeNull();
    expect(stepOf(container, "look").name).toContain(" · Research");
  } finally { await unmount(); }
});

it("reads a step a Hide sends by its old kind as the general step of that preset, and draws a general step by its preset", async () => {
  // PRD node-presets D-11, B9: a Hide from before general steps, and the frame of a newer one, name a research or verify step by
  // that old kind; this bundle reads it as a general step with that preset, and draws a working one with its preset's word.
  const old = { ...node("cause", "working", { delivery: null }), kind: "research" } as unknown as PhoneMissionNode;
  const checked = { ...node("together", "working", { delivery: null }), kind: "verify" } as unknown as PhoneMissionNode;
  const ship = node("ship", "working", { kind: "general", preset: "deploy", icon: "rocket", delivery: null });
  const { container, click, store, unmount } = await connect([mission("m-run", { nodes: [old, checked, ship] })]);
  try {
    const read = store.usePhone.getState().missions![0]!.nodes.map((step) => [step.key, step.kind, step.preset ?? null]);
    expect(read).toEqual([["cause", "general", "research"], ["together", "general", "verify"], ["ship", "general", "deploy"]]);
    await click('[data-phone-tab="missions"]');
    await click('[data-phone-mission="m-run"]');
    const label = (key: string) => stepOf(container, key).name;
    expect(label("cause")).toContain("Research");
    expect(label("together")).toContain("Verify");
    expect(label("ship")).toContain("Deploy");
  } finally {
    await unmount();
  }
});

it("draws a mission's asks on its one 내 차례 row, the first the core says was asked leading and the rest counted with the next named (mission-126 A1)", async () => {
  const now = Date.now();
  const held = [{ key: "a", title: "Step a", reason: "worker_ended" as const, pr: null, since_unix_ms: now - 25 * 60_000 }];
  const nodes = [node("a", "working", { attention: { reason: "worker_ended", pr: null, to: "conductor", since_unix_ms: now - 25 * 60_000 } }), node("bots", "working")];
  const asks = [{ kind: "safety_net" as const, since_unix_ms: now - 25 * 60_000 }, { kind: "worker_blocked" as const, node: "bots", cause: "child_blocked" as const, since_unix_ms: now - 60_000 }];
  const both = mission("m-both", { nodes, safety_net: { conductor_present: true, since_unix_ms: now - 25 * 60_000, nodes: held }, asks });
  const { container, serve, unmount } = await connect([both]);
  try {
    await serve(listing(["m-both"]));
    const group = container.querySelector('[data-phone-group="needs_you"]')!;
    expect(group.querySelectorAll("[data-phone-mission]")).toHaveLength(1);
    expect(group.querySelector("[data-phone-mission-line]")?.textContent).toBe("1 stuck · The Conductor has not settled them yet · +1 more (Step bots · waiting for approval)");
  } finally {
    await unmount();
  }
});

it("stands a merge wait whose core asks nothing in 머지 기다림 with no count, and one whose merge it asks in 내 차례 (mission-126 A1)", async () => {
  const left = [node("x", "done", { pr: 3, pr_state: "mergeable", landing: { state: "left", action: "merge" } })];
  const quiet = mission("m-wait", { status: "merge_wait", nodes: left, landing_order: ["x"], asks: [] });
  const asked = mission("m-merge", { status: "merge_wait", nodes: left, landing_order: ["x"], asks: [{ kind: "merge", nodes: ["x"], since_unix_ms: 5 }] });
  const { container, click, unmount } = await connect([quiet, asked]);
  try {
    await click('[data-phone-tab="missions"]');
    const grouped = (name: string) => [...container.querySelectorAll(`[data-phone-mission-group="${name}"] [data-phone-mission]`)].map((row) => row.getAttribute("data-phone-mission"));
    expect([grouped("turn"), grouped("merge_wait")]).toEqual([["m-merge"], ["m-wait"]]);
    // Only 알림 carries a number on the bar (mission-131).
    expect(container.querySelector('[data-phone-tab="missions"]')!.getAttribute("data-phone-tab-count")).toBeNull();
  } finally {
    await unmount();
  }
});

it("lists a mission that is its own 내 차례 item in the agent list's 내 차례 and counts it on the 에이전트 tab, as the desktop counts it", async () => {
  const now = Date.now();
  const held = [{ key: "a", title: "Step a", reason: "worker_ended" as const, pr: null, since_unix_ms: now - 25 * 60_000 }];
  const nodes = [node("a", "working", { attention: { reason: "worker_ended", pr: null, to: "conductor", since_unix_ms: now - 25 * 60_000 } })];
  const net = mission("m-net", { nodes, safety_net: { conductor_present: true, since_unix_ms: now - 25 * 60_000, nodes: held } });
  const { container, click, serve, unmount } = await connect([net, mission("m-run")]);
  try {
    // A list that names none adds nothing.
    await serve(listing([]));
    expect(container.querySelector('[data-phone-group="needs_you"]')).toBeNull();
    expect(container.querySelector('[data-phone-tab="agents"]')!.getAttribute("data-phone-tab-count")).toBeNull();
    await serve(listing(["m-net"]));
    const group = container.querySelector('[data-phone-group="needs_you"]')!;
    expect(group.querySelector("[data-phone-group-count]")!.textContent).toBe("1");
    expect([...group.querySelectorAll("[data-phone-mission]")].map((row) => row.getAttribute("data-phone-mission"))).toEqual(["m-net"]);
    expect(group.querySelector("[data-phone-mission-line]")?.textContent).toBe("1 stuck · The Conductor has not settled them yet");
    expect(container.querySelector('[data-phone-tab="agents"]')!.getAttribute("data-phone-tab-count")).toBe("1");
    // The row opens the mission's page.
    await click('[data-phone-group="needs_you"] [data-phone-mission="m-net"]');
    expect(container.querySelector('[data-phone-back="missions"]')).not.toBeNull();
    // Resolved, the computer names it no more and the line goes.
    await serve(listing([]));
    await click('[data-phone-back="missions"]');
    await click('[data-phone-tab="agents"]');
    expect(container.querySelector('[data-phone-group="needs_you"]')).toBeNull();
    expect(container.querySelector('[data-phone-tab="agents"]')!.getAttribute("data-phone-tab-count")).toBeNull();
  } finally {
    await unmount();
  }
});

it("shows a done step's newest kept picture beside its row with the count, opens them large from the newest and keeps the row's press", async () => {
  vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: (blob: Blob) => `blob:${blob.size}`, revokeObjectURL: () => {} }));
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  const worker = { device_id: "local", pane_id: "w1:p2" };
  const [older, newest, lone] = ["0".repeat(32), "1".repeat(32), "2".repeat(32)];
  const page = mission("m-pic", { nodes: [
    node("a", "done", { agent: worker, pictures: [{ still: older, label: "Before" }, { still: newest, label: "After" }] }),
    // A step that kept no picture, as every step from a Mac before pictures: its row as before.
    node("b", "done"),
    node("c", "done", { pictures: [{ still: lone, label: "Lone" }] }),
  ] });
  const { container, click, serve, socket, unmount } = await connect([page]);
  const opened = () => socket.sent.filter((message) => message.type === "still_open");
  const jpeg = btoa(String.fromCharCode(0xff, 0xd8, 0xff, 0xe0, 1, 2, 3));
  const serveImage = async (asked: Record<string, unknown>) => {
    const [request_id, view_id] = [asked.request_id as string, asked.still as string];
    await serve({ type: "look_head", request_id, view_id, mode: "image", size: 7, total: 7, truncated: false, chunks: 1 });
    await serve({ type: "look_chunk", request_id, seq: 0, data: jpeg });
    await serve({ type: "look_end", request_id, view_id });
  };
  try {
    const row = {
      kind: "agent" as const, ...worker, root_pane_id: worker.pane_id, group: "working" as const, mark: "going" as const, wait: null, descendants_working: 0, agent_kind: "claude",
      title: "worker", place: null, device_label: null, changed_at_unix_ms: null, line: null, status_code: "working" as const, demand: "none", emphasized: false, holds_notification: false,
    };
    await serve({ type: "agents", groups: [{ group: "working", count: 1, rows: [row] }], devices: [], interface_language: "en", color_theme: null });
    await click('[data-phone-tab="missions"]');
    await click('[data-phone-mission="m-pic"]');
    // The newest picture stands at the row's right with how many there are, a frame empty while it is read.
    const picture = (key: string) => container.querySelector(`[data-phone-step-pictured="${key}"] [data-phone-step-picture]`);
    expect(picture("a")?.getAttribute("data-phone-step-picture")).toBe(newest);
    expect(picture("a")?.querySelector("[data-phone-step-picture-count]")?.textContent).toBe("2");
    expect(picture("a")?.querySelector("[data-phone-step-picture-read]")?.getAttribute("data-phone-step-picture-read")).toBe("false");
    expect(picture("a")?.getAttribute("aria-label")).toBe("Open 2 pictures · After");
    expect(picture("c")?.querySelector("[data-phone-step-picture-count]"), "one picture has no count").toBeNull();
    expect(container.querySelector('[data-phone-step-pictured="b"]')).toBeNull();
    expect(container.querySelector('[data-phone-step="b"]')).not.toBeNull();
    // The picture is its own press, never inside the row's.
    expect(picture("a")?.closest("[data-phone-step]")).toBeNull();
    // One picture is read at a time, over the phone link by its name.
    expect(opened().map((message) => message.still)).toEqual([newest]);
    await serveImage(opened()[0]!);
    expect(socket.sent.filter((message) => message.type === "look_ack")).toEqual([{ type: "look_ack", request_id: opened()[0]!.request_id, seq: 0 }]);
    expect(picture("a")?.querySelector("img")?.getAttribute("src")).toBe("blob:7");
    // The next one the computer no longer keeps: its step draws no small frame.
    expect(opened().map((message) => message.still)).toEqual([newest, lone]);
    await serve({ type: "look_result", request_id: opened()[1]!.request_id as string, view_id: lone, state: "not_found" });
    expect(container.querySelector('[data-phone-step-pictured="c"]')).toBeNull();
    expect(container.querySelector('[data-phone-step="c"]')).not.toBeNull();
    // The picture opens them large at the newest, and ‹ goes back to the older one, read as it is shown.
    await click('[data-phone-step-picture]');
    expect(document.querySelector("[data-image-preview]")?.getAttribute("data-image-preview")).toBe("1");
    expect(document.querySelector("[data-image-preview-count]")?.textContent).toBe("2 / 2");
    expect(document.querySelector("[data-image-preview] img")?.getAttribute("alt")).toBe("After");
    expect(socket.sent.some((message) => message.type === "open"), "the picture does not open the worker").toBe(false);
    await act(async () => document.querySelector<HTMLElement>('[data-image-preview-step="-1"]')!.click());
    expect(document.querySelector("[data-image-preview]")?.getAttribute("data-image-preview")).toBe("0");
    expect(document.querySelector("[data-image-preview-loading]"), "an empty room while the older picture is read").not.toBeNull();
    expect(opened().at(-1)?.still).toBe(older);
    await serveImage(opened().at(-1)!);
    expect(document.querySelector("[data-image-preview] img")?.getAttribute("alt")).toBe("Before");
    await act(async () => document.querySelector<HTMLElement>('[data-image-preview] [aria-label="Close"]')!.click());
    expect(document.querySelector("[data-image-preview]")).toBeNull();
    // The row's own press still opens the worker's conversation.
    await click('[data-phone-step="a"]');
    expect(socket.sent.filter((message) => message.type === "open").map((message) => message.pane_id)).toEqual(["w1:p2"]);
  } finally {
    await unmount();
  }
});

it("asks again for a picture whose read opening or closing the worker cut off, and draws it when the step list comes back", async () => {
  vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: (blob: Blob) => `blob:${blob.size}`, revokeObjectURL: () => {} }));
  vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
  const worker = { device_id: "local", pane_id: "w1:p2" };
  const newest = "1".repeat(32);
  const page = mission("m-cut", { nodes: [node("a", "done", { agent: worker, pictures: [{ still: newest, label: "After" }] })] });
  const { container, click, serve, socket, unmount } = await connect([page]);
  const jpeg = btoa(String.fromCharCode(0xff, 0xd8, 0xff, 0xe0, 1, 2, 3));
  try {
    const row = {
      kind: "agent" as const, ...worker, root_pane_id: worker.pane_id, group: "working" as const, mark: "going" as const, wait: null, descendants_working: 0, agent_kind: "claude",
      title: "worker", place: null, device_label: null, changed_at_unix_ms: null, line: null, status_code: "working" as const, demand: "none", emphasized: false, holds_notification: false,
    };
    await serve({ type: "agents", groups: [{ group: "working", count: 1, rows: [row] }], devices: [], interface_language: "en", color_theme: null });
    await click('[data-phone-tab="missions"]');
    await click('[data-phone-mission="m-cut"]');
    const cut = socket.sent.find((message) => message.type === "still_open")!;
    // Opening the worker ends the computer's transfer, the picture's too: the phone asks for it again under a new request.
    await click('[data-phone-step="a"]');
    const order = socket.sent.filter((message) => message.type === "still_open" || message.type === "open").map((message) => message.type);
    expect(order).toEqual(["still_open", "open", "still_open"]);
    const again = socket.sent.filter((message) => message.type === "still_open").at(-1)!;
    expect(again.still).toBe(newest);
    expect(again.request_id).not.toBe(cut.request_id);
    // Back to the steps, which stayed up under the worker: closing it ends that read too, and the picture is asked for once more, after the close.
    await click('[data-phone-back="true"]');
    const kinds = socket.sent.map((message) => message.type).filter((type) => ["still_open", "open", "close"].includes(type as string));
    expect(kinds).toEqual(["still_open", "open", "still_open", "close", "still_open"]);
    const last = socket.sent.filter((message) => message.type === "still_open").at(-1)!;
    expect(last.still).toBe(newest);
    // A late frame of a read that was cut off is nobody's.
    await serve({ type: "look_end", request_id: again.request_id as string, view_id: newest });
    const picture = () => container.querySelector('[data-phone-step-pictured="a"] [data-phone-step-picture] img');
    expect(picture(), "an empty frame while it is read").toBeNull();
    await serve({ type: "look_head", request_id: last.request_id as string, view_id: newest, mode: "image", size: 7, total: 7, truncated: false, chunks: 1 });
    await serve({ type: "look_chunk", request_id: last.request_id as string, seq: 0, data: jpeg });
    await serve({ type: "look_end", request_id: last.request_id as string, view_id: newest });
    expect(picture()?.getAttribute("src")).toBe("blob:7");
    expect(socket.sent.filter((message) => message.type === "still_open"), "the step list back joins the read in flight").toHaveLength(3);
  } finally {
    await unmount();
  }
});
