import { describe, expect, it } from "vitest";
import table from "../../contracts/notice-surfaces.json";
import type { PeerUpdateLine } from "./agentScope";
import { botGroupTurn } from "./threadTabs";
import { botTileDot, botTiles } from "./deskBots";
import { tileCounts } from "./devices";
import { peerMachines } from "./guestWork";
import { missionEntry } from "./missionList";
import { missionTurn } from "./missions";
import { noticeItem } from "./noticeStandIn";
import { missionListed, type Notice, type NoticePlace } from "./notices";
import { missionEntries } from "./mobile/missionModel";
import { ownRowsOf, type OwnFrames } from "./mobile/gather";
import type { PhoneAutomation, PhoneBot, PhoneBotAsk, PhoneMission, PhoneNotices, PhoneThreadRow } from "./mobile/protocol";
import { listedRests, listedWorks, ownAskGroup } from "./ownAsks";
import type { Automation, DeskThreadsSection, Mission, SnapshotRest } from "./snapshot";
import { taskList } from "./taskList";
import { frontOwnAsks } from "./useSidebarAsks";

// The screens against the notice table the core writes (`contracts/notice-surfaces.json`, mission-132): for every kind
// of item, what the core sends with one item of that kind, its sections and its one notice list (`navigator.notices`,
// mission-135), and where the screens' functions put it, as the table says or as its known gap says. That the core
// builds the list as the table says is `hide-core/src/runtime/tests/notice_table.rs`'s; a surface a kind's item has no
// screen function on is left out here. The phone's 에이전트 tab and icon show the number its core counts
// (`PhoneNotices::needs_you`), which that Rust test reads; the phone draws it as it comes.

type Place = "needs_you" | "done" | "working" | "seen" | "counted";
type Cell = Place | null;
type Gap = { number: number; kind: string; surface: string; today: Cell; decider: "core" | "screen"; reason: string };
const contract = table as unknown as { surfaces: { surface: string }[]; kinds: { kind: string; shows: Record<string, Cell> }[]; known_gaps: Gap[] };

const LOCAL = "local";
const PEER = "other";
const OWN = { mission_asks: "needs_you", automation_asks: "needs_you", automation_looks: "done", desk_asks: "needs_you", desk_reads: "done", peer_updates: "needs_you" } as const;

/** What the core sends with one item in it: this Mac's scope, its sections, a paired machine's work and the phone's frames. */
type World = {
  scope?: { groups?: { needs_you: number; done: number }; mission_asks?: string[]; automation_asks?: string[]; automation_looks?: string[]; desk_asks?: number[]; desk_reads?: number[]; peer_updates?: PeerUpdateLine[] };
  missions?: Mission[];
  automations?: Automation[];
  desk?: Partial<DeskThreadsSection>;
  /** Hide Bot's group of thread tabs in the checkout, by thread. */
  threadTabs?: number[];
  peer?: { needs_you: number; done: number; rows: { id: string; group: "needs_you" | "done"; mark: string }[]; lines_needs_you?: number; lines?: { kind: string; id: string; title: string }[]; lines_done?: number; done_lines?: { kind: string; id: string; title: string }[] };
  /** The phone's frames that carry the words of its own lines: its missions, whether its automations frame holds the automation, and Hide Bot's lines. */
  phone?: { missions?: Mission[]; automations?: boolean; bots?: { asks: PhoneBotAsk[]; resting: PhoneBotAsk[] } };
  /** The core's one notice list: each item as `listed` makes it; the tiles are counted from it as the core counts them. */
  notices?: Notice[];
};

/** One item of the core's list, alerting as its kind's row says. */
const listed = noticeItem;

/** What the screens of one kind's item are derived from: the item's family, which says the surfaces a screen derives for it. */
type Fixture = { family: "agent" | "mission" | "automation" | "thread" | "peer_update" | "peer"; world: World };

function mission(id: string, status: Mission["status"], asks: Mission["asks"]): Mission {
  return { id, title: id, workspace_id: "w", project: "/repo", checkout_path: "/repo", device_id: LOCAL, status, scope: "pr", cap: 4, exempt: false, strength: null, conductor: null, nodes: [{ key: "fix", title: "Fix it", kind: "change", depends_on: [], status: "working", attention: { reason: "conductor_failed", pr: null, to: "operator", since_unix_ms: 1, choices: ["leave", "drop"] } }], merge_order: [], landing_order: [], stack_waiting: 0, check: null, github: null, decision: null, question: null, answer: null, answer_failed: null, delay: null, report: null, created_at_unix_ms: 1, started_at_unix_ms: 1, closed_at_unix_ms: status === "running" ? null : 2, running: 0, stale: false, github_stale: false, github_read_at_unix_ms: null, asks } as unknown as Mission;
}

const RAISE: Mission["asks"] = [{ kind: "attention", node: "fix", since_unix_ms: 1 }];

function automation(extra: Partial<Automation> & { once?: boolean } = {}): Automation {
  const { once = false, ...over } = extra;
  const schedule = once ? { kind: "once" as const, date: "2026-01-01", time: "09:00" } : { kind: "daily" as const, time: "09:00" };
  return { id: "item", name: "item", task: "Look", schedule, reads_as: schedule, next_run_at_unix_ms: null, agent: { kind: "claude" }, folder: { path: "/srv/notes", default: true, worktree: false }, running: false, done: once, unseen: 0, records: [], ...over } as Automation;
}

function run(seen: boolean, extra: Record<string, unknown> = {}): Automation["records"][number] {
  return { kind: "run", number: 1, trigger: "scheduled", started_at_unix_ms: 10, ended_at_unix_ms: 10, state: "succeeded", attempt: 1, opened: false, resumable: true, conversation_missing: false, seen, ...extra } as Automation["records"][number];
}

function threadRow(mark: string, extra: Record<string, unknown> = {}) {
  return { number: 1, bot: "hide", title: "thread", state: "done", mark, mark_read: false, unread: false, ...extra };
}

/** The bots a computer's bots frame lists: Hide Bot alone. */
const PHONE_BOTS = [{ id: "hide", name: "Hide Bot", default: true }] as unknown as PhoneBot[];

const asking = { id: "ask-1", thread: 1, bot: "hide", title: "thread", since_unix_ms: 1, ask: { kind: "bot", line: "Merge?" } };

/** A mission that asks, as the core sends it: in its scope's list (unless put away), its section and the phone's frames. */
function missionWorld(status: Mission["status"], inList: boolean): Fixture {
  const items = [mission("m1", status, RAISE)];
  const ids = inList ? ["m1"] : [];
  const kind = status === "running" ? "mission_ask" : "finished_mission_ask";
  const notices = ids.map((id) => listed(kind, { kind: "mission", device: LOCAL, id }, "needs_you"));
  return { family: "mission", world: { scope: { groups: { needs_you: ids.length, done: 0 }, mission_asks: ids }, missions: items, phone: { missions: items }, notices } };
}

/** An automation that asks or reads as the core sends it: its scope's lists, and the phone's automations frame holding it unless past its budget. */
function automationWorld(item: Automation, lists: { asks?: string[]; looks?: string[]; asksOmitted?: number; rests?: number[] } = {}): Fixture {
  const asks = lists.asks ?? [];
  const looks = lists.looks ?? [];
  const omitted = lists.asksOmitted ?? 0;
  const bot = item.bot !== undefined;
  const place = (run?: number): NoticePlace => ({ kind: "automation", device: LOCAL, id: item.id, ...(run === undefined ? {} : { run }) });
  const notices = [
    ...[...asks, ...(omitted ? ["item"] : [])].map(() => listed(bot ? "bot_automation_paused" : "automation_paused", place(), "needs_you")),
    ...looks.map(() => listed(bot ? "bot_automation_no_post" : "automation_look", place(), "done")),
    ...(lists.rests ?? []).map((run) => listed("automation_rest", place(run), "seen")),
  ];
  return {
    family: "automation",
    world: { scope: { groups: { needs_you: asks.length + omitted, done: looks.length }, automation_asks: [...asks, ...(omitted ? ["item"] : [])], automation_looks: looks }, automations: [item], phone: { automations: omitted === 0 }, notices },
  };
}

/**
 * A thread as the core sends it: the scope names it when it asks (`desk_asks`) or has a reply to read (`desk_reads`),
 * and the notice list holds it there, resting (`rests`) or at work (`works`); off, Hide Bot is on no list.
 */
function threadWorld(desk: Partial<DeskThreadsSection>, asks: boolean, reads = false, also: { rests?: boolean; works?: boolean; screen?: boolean } = {}): Fixture {
  const place: NoticePlace = { kind: "bot", device: LOCAL, bot: "hide", thread: 1 };
  const notices = [
    ...(asks ? [listed(also.screen ? "bot_thread_screen_asks" : "bot_thread_asks", place, "needs_you")] : []),
    ...(reads ? [listed("bot_thread_unread_reply", place, "done")] : []),
    ...(also.rests ? [listed("bot_thread_read_question", place, "seen")] : []),
    ...(also.works ? [listed("bot_thread_working", place, "working")] : []),
  ];
  return { family: "thread", world: { scope: { groups: { needs_you: asks ? 1 : 0, done: reads ? 1 : 0 }, desk_asks: asks ? [1] : [], desk_reads: reads ? [1] : [] }, desk, threadTabs: [1], phone: { bots: { asks: asks ? [asking as unknown as PhoneBotAsk] : [], resting: also.rests ? [asking as unknown as PhoneBotAsk] : [] } }, notices } };
}

function agentWorld(group: "needs_you" | "done" | "working" | "seen", kind: Notice["kind"]): Fixture {
  const counted = group === "needs_you" || group === "done";
  const notices = counted ? [listed(kind, { kind: "pane", device: LOCAL, pane_id: "w1:p1" }, group)] : [];
  return { family: "agent", world: { scope: { groups: { needs_you: group === "needs_you" ? 1 : 0, done: group === "done" ? 1 : 0 } }, notices } };
}

/** One item of each kind as the core sends it today; a kind the table names and this does not fails below. */
const FIXTURES: Record<string, () => Fixture> = {
  agent_turn: () => agentWorld("needs_you", "agent_turn"),
  // A connected device's pane: the core counts it on that device's scope, which the screens read as this Mac's.
  device_agent_turn: () => agentWorld("needs_you", "device_agent_turn"),
  agent_done: () => agentWorld("done", "agent_done"),
  agent_working: () => agentWorld("working", "agent_working"),
  agent_resting: () => agentWorld("seen", "agent_resting"),
  mission_ask: () => missionWorld("running", true),
  finished_mission_ask: () => missionWorld("done", true),
  put_away_mission_ask: () => missionWorld("running", false),
  // A mission a Hide Bot thread's session conducts: its thread's line calls (with-hide/hide issue 3802); this item, in no scope's list,
  // keeps it in the Missions list's and the phone's 미션 tab's 내 차례.
  thread_mission_ask: () => {
    const items = [mission("m1", "running", RAISE)];
    return { family: "mission", world: { scope: { groups: { needs_you: 0, done: 0 }, mission_asks: [] }, missions: items, phone: { missions: items }, notices: [listed("thread_mission_ask", { kind: "mission", device: LOCAL, id: "m1" }, "needs_you")] } };
  },
  automation_paused: () => automationWorld(automation({ paused: { reason: "login_expired", at_unix_ms: 1 } }), { asks: ["item"] }),
  // The core never names it, so no list holds it.
  automation_paused_by_operator: () => automationWorld(automation({ paused: { reason: "operator", at_unix_ms: 1 } })),
  automation_look: () => automationWorld(automation({ once: true, look_run: 1, unseen: 1, records: [run(false)] }), { looks: ["item"] }),
  automation_rest: () => automationWorld(automation({ once: true, records: [run(true)] }), { rests: [1] }),
  automation_unseen_run: () => automationWorld(automation({ unseen: 1, records: [run(false, { has_results: true })] })),
  automation_past_phone_frame: () => automationWorld(automation({ paused: { reason: "login_expired", at_unix_ms: 1 } }), { asksOmitted: 1 }),
  bot_automation_posted: () => automationWorld(automation({ once: true, agent: undefined, folder: undefined, bot: { id: "hide" }, records: [run(true, { thread: { number: 1, bot: "hide" } })] } as Partial<Automation>)),
  bot_automation_no_post: () => automationWorld(automation({ once: true, agent: undefined, folder: undefined, bot: { id: "hide" }, look_run: 1, unseen: 1, records: [run(false, { state: "failed", reason: "desk_not_started" })] } as Partial<Automation>), { looks: ["item"] }),
  bot_automation_paused: () => automationWorld(automation({ once: true, agent: undefined, folder: undefined, bot: { id: "hide" }, paused: { reason: "bot_deleted", at_unix_ms: 1 } } as Partial<Automation>), { asks: ["item"] }),
  bot_thread_asks: () => threadWorld({ rows: [threadRow("turn", { state: "asking" })], bots: [{ bot: "hide", unread: false, turn: true }], asks: [asking] } as unknown as DeskThreadsSection, true),
  // Hide's own question for using the screen (mission-156 takeover): the thread's question line on every screen.
  bot_thread_screen_asks: () => threadWorld({ rows: [threadRow("turn", { state: "asking" })], bots: [{ bot: "hide", unread: false, turn: true }], asks: [{ ...asking, screen: "s-1-a" }] } as unknown as DeskThreadsSection, true, false, { screen: true }),
  bot_thread_unread_reply: () => threadWorld({ rows: [threadRow("done", { unread: true })], bots: [{ bot: "hide", unread: true, turn: false }], reads: [1] } as unknown as DeskThreadsSection, false, true),
  bot_thread_read_question: () => threadWorld({ rows: [threadRow("turn", { state: "asking", mark_read: true })], bots: [{ bot: "hide", unread: false, turn: false }], resting: [asking] } as unknown as DeskThreadsSection, false, false, { rests: true }),
  bot_thread_working: () => threadWorld({ rows: [threadRow("going", { state: "thinking" })], bots: [{ bot: "hide", unread: false, turn: false }] } as unknown as DeskThreadsSection, false, false, { works: true }),
  // Off, the core names no ask, sends no bots frame, draws the row read and its tile without a dot, and lists none of
  // it; the section keeps the thread's row, its ask and its resting line.
  bot_thread_asks_while_off: () => threadWorld({ rows: [threadRow("turn", { state: "asking", mark_read: true })], bots: [{ bot: "hide", unread: false, turn: false }], asks: [asking] } as unknown as DeskThreadsSection, false),
  bot_thread_read_while_off: () => threadWorld({ rows: [threadRow("turn", { state: "asking", mark_read: true })], bots: [{ bot: "hide", unread: false, turn: false }], resting: [asking] } as unknown as DeskThreadsSection, false),
  // An update this computer asked of a paired machine that did not happen: the core names it on its own scope alone, and
  // no phone frame carries it (issue 3786).
  peer_update_failed: () => ({
    family: "peer_update",
    world: {
      scope: { groups: { needs_you: 1, done: 0 }, peer_updates: [{ device_id: PEER, name: "Other", update: "update_download_failed", since_unix_ms: 1 }] },
      notices: [listed("peer_update_failed", { kind: "peer_update", device: LOCAL, peer: PEER }, "needs_you")],
    },
  }),
  peer_agent_turn: () => ({ family: "peer", world: { peer: { needs_you: 1, done: 0, rows: [{ id: "w1:p1", group: "needs_you", mark: "turn" }] } } }),
  // The paired machine tells its mission's line beside its agent rows (`peer_work::told`), which the core lists under it.
  peer_own_line: () => ({
    family: "peer",
    world: {
      peer: { needs_you: 0, done: 0, rows: [], lines_needs_you: 1, lines: [{ kind: "mission", id: "m1", title: "Ship it" }] },
      notices: [listed("peer_own_line", { kind: "peer_line", device: PEER, line: "mission", id: "m1" }, "needs_you")],
    },
  }),
  // Its bot's reply to read, told in its own list (mission-181).
  peer_done_line: () => ({
    family: "peer",
    world: {
      peer: { needs_you: 0, done: 0, rows: [], lines_done: 1, done_lines: [{ kind: "bot", id: "desk:7", title: "#7 Ship it" }] },
      notices: [listed("peer_done_line", { kind: "peer_line", device: PEER, line: "bot", id: "desk:7" }, "done")],
    },
  }),
};

function restOf(world: World): SnapshotRest {
  const scope = { groups: { needs_you: 0, done: 0, working: 0, seen: 0 }, own_groups: OWN, mission_asks: [], automation_asks: [], automation_looks: [], desk_asks: [], ...world.scope };
  const devices: unknown[] = [{ id: LOCAL, label: "This Mac", kind: "local", state: "local", message: null, agent_scope: { ...scope, groups: { working: 0, seen: 0, ...scope.groups } } }];
  if (world.peer) devices.push({ id: PEER, label: "Other", kind: "peer", state: "ready", message: null, peer_key: "k1" });
  const peer_work = world.peer ? [{ key: "k1", device_id: PEER, ...world.peer, rows: world.peer.rows.map((row) => ({ title: row.id, agent_kind: "claude", status_code: "question", ...row })) }] : [];
  // The tiles as the core counts them: this Mac's its counted items, a paired machine's what it told.
  const items = world.notices ?? [];
  const count = (group: string) => items.filter((item) => item.alerts.count && item.place.device === LOCAL && item.group === group).length;
  const tiles = [{ device: LOCAL, needs_you: count("needs_you"), done: count("done") }, ...(world.peer ? [{ device: PEER, needs_you: world.peer.needs_you + (world.peer.lines_needs_you ?? 0), done: world.peer.done + (world.peer.lines_done ?? 0) }] : [])];
  return { navigator: { focused_device_id: LOCAL, devices, peer_work, notices: { items, tiles } }, missions: { items: world.missions ?? [] } } as unknown as SnapshotRest;
}

function section(world: World) {
  return world.automations ? ({ items: world.automations, unseen: 0 } as never) : null;
}

function desk(world: World): DeskThreadsSection | null {
  return world.desk ? ({ rows: [], live_rows: [], bots: [], asks: [], resting: [], ...world.desk } as DeskThreadsSection) : null;
}

function groupOf(groups: readonly (string | null)[]): Cell {
  for (const group of ["needs_you", "done", "working", "seen"] as const) if (groups.includes(group)) return group;
  return null;
}

/**
 * The phone's notice list as its core sends it: the list's items with no agent row of their own (a pane's is its row in the agents
 * frame). Which kinds a phone is sent and the count are the core's (`PhoneNotices::project`, Rust-tested); here the phone draws them.
 */
function phoneList(items: readonly Notice[]): PhoneNotices {
  return { items: items.filter((item) => item.place.kind !== "pane"), omitted: 0, needs_you: 0 };
}

/** The phone's frames that carry the words its own lines draw. */
function phoneFrames(world: World, deskThreads: DeskThreadsSection | null): OwnFrames {
  const phone = world.phone ?? {};
  return {
    missions: (phone.missions ?? null) as unknown as PhoneMission[] | null,
    automations: (phone.automations ? world.automations ?? [] : []) as unknown as PhoneAutomation[],
    bots: phone.bots ? { bots: PHONE_BOTS, rows: (deskThreads?.rows ?? []) as unknown as PhoneThreadRow[], ...phone.bots } : null,
  };
}

/** Where the screens' own functions put the item, on each surface they derive for its family. */
function observe({ family, world }: Fixture): Record<string, Cell> {
  const rest = restOf(world);
  const automations = section(world);
  const deskThreads = desk(world);
  const phone = world.phone ?? {};
  const cells: Record<string, Cell> = {};
  const phoneNotices = phoneList(world.notices ?? []);
  const asks = frontOwnAsks({ rest, automations, deskThreads }, LOCAL);
  const notices = rest.navigator!.notices!;
  const rests = listedRests(notices, automations, deskThreads, LOCAL);
  const works = listedWorks(notices, deskThreads, LOCAL);
  const peers = (["needs_you", "done"] as const).flatMap((group) => peerMachines(rest, group).flatMap(({ rows, lines }) => [...rows, ...lines].map(() => group)));
  if (family !== "agent") {
    const listed = taskList(null, LOCAL, new Map(), [], "status", [], [...asks, ...works], [], rests);
    cells.sidebar = groupOf([...asks.map(ownAskGroup), ...peers]);
    cells.tasks = groupOf([...listed.groups.flatMap((group) => group.bands.flatMap((band) => band.asks.map(ownAskGroup))), ...listed.rests.map(() => "seen"), ...peers]);
  }
  const missions = world.missions ?? [];
  const phoneMissions = (phone.missions ?? []) as unknown as PhoneMission[];
  cells.missions = missions.some((one) => missionEntry(one, () => null, notices).group === "turn") ? "needs_you" : null;
  cells.phone_missions = missionEntries(phoneMissions, phoneNotices).some((entry) => entry.group === "turn") ? "needs_you" : null;
  if (family === "mission") cells.row_mark = missions.some((one) => missionTurn(one, missionListed(notices, one.id)) !== null) ? "needs_you" : null;
  if (family === "thread") {
    const head = botGroupTurn({ threads: (world.threadTabs ?? []).map((thread) => ({ thread, tab_id: `t${thread}` })) }, notices);
    cells.row_mark = head ? "needs_you" : null;
  }
  const dot = botTileDot(botTiles([{ id: "hide" }], deskThreads, notices)[0]!);
  cells.bot_tile = dot === "turn" ? "needs_you" : dot === "unread" ? "done" : dot;
  const tiles = [tileCounts(rest, [], LOCAL), ...(world.peer ? [tileCounts(rest, [], PEER)] : [])];
  cells.device_tile = tiles.some((tile) => tile.needs_you > 0) ? "needs_you" : tiles.some((tile) => tile.done > 0) ? "done" : null;
  if (family !== "agent" && family !== "peer") {
    cells.phone = groupOf(ownRowsOf(phoneNotices, phoneFrames(world, deskThreads)).filter((own) => own.rows.length > 0).map((own) => own.group));
  }
  return cells;
}

const gapOf = (kind: string, surface: string) => contract.known_gaps.find((gap) => gap.kind === kind && gap.surface === surface);

/** The surfaces a screen derives for each family's item, which `observe` must read every time: a cell it stops reading fails. */
const SURFACES: Record<Fixture["family"], readonly string[]> = {
  agent: ["missions", "phone_missions", "bot_tile", "device_tile"],
  mission: ["sidebar", "tasks", "missions", "phone_missions", "row_mark", "bot_tile", "device_tile", "phone"],
  automation: ["sidebar", "tasks", "missions", "phone_missions", "bot_tile", "device_tile", "phone"],
  thread: ["sidebar", "tasks", "missions", "phone_missions", "row_mark", "bot_tile", "device_tile", "phone"],
  peer_update: ["sidebar", "tasks", "missions", "phone_missions", "bot_tile", "device_tile", "phone"],
  peer: ["sidebar", "tasks", "missions", "phone_missions", "bot_tile", "device_tile"],
};

/** What a screen can show of a cell: a bot group's head draws only the turn of one of its threads, no other mark. */
function shown(family: Fixture["family"], surface: string, cell: Cell): Cell {
  return family === "thread" && surface === "row_mark" && cell !== "needs_you" ? null : cell;
}

describe("the notice table on the screens (mission-132)", () => {
  it("has one fixture for each kind the core's table names", () => {
    expect(Object.keys(FIXTURES).sort()).toEqual(contract.kinds.map((row) => row.kind).sort());
  });

  it("puts each kind where the table says, or where its known gap says while that gap stands", () => {
    const wrong: string[] = [];
    const checked = new Set<string>();
    for (const { kind, shows } of contract.kinds) {
      const fixture = FIXTURES[kind];
      if (!fixture) continue;
      const built = fixture();
      const cells = observe(built);
      if (Object.keys(cells).sort().join() !== [...SURFACES[built.family]].sort().join()) wrong.push(`${kind}: the screens read ${Object.keys(cells).sort().join(", ")}`);
      for (const [surface, cell] of Object.entries(cells)) {
        const gap = gapOf(kind, surface);
        const expected = shown(built.family, surface, gap ? gap.today : (shows[surface] ?? null));
        if (cell !== expected) wrong.push(`${kind} on ${surface}: the screen shows ${cell ?? "-"}, ${gap ? "its known gap" : "the table"} says ${expected ?? "-"}`);
        checked.add(`${kind}/${surface}`);
      }
    }
    expect(wrong).toEqual([]);
    // Every gap a screen decides is one this test still sees.
    const screenGaps = contract.known_gaps.filter((gap) => gap.decider === "screen").map((gap) => `${gap.kind}/${gap.surface}`);
    expect(screenGaps.filter((gap) => !checked.has(gap))).toEqual([]);
  });

  it("reads only surfaces the table names", () => {
    const surfaces = contract.surfaces.map((row) => row.surface);
    expect(Object.values(SURFACES).flat().filter((surface) => !surfaces.includes(surface))).toEqual([]);
  });
});
