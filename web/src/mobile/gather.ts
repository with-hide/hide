// The phone's gathered view (PRD device-connect-iroh D-56, D-69, B55, B62):
// every group of every computer this phone is paired with, in one list, each
// row marked with its computer. Each computer's core decides its own rows,
// their groups and order by the desktop 태스크 list's rule; this joins
// them, each computer's rows in its own order, and says, per computer, why
// its rows are not there yet. Pure, so every rule is tested without a socket.

import { deviceBotFace } from "../deviceBots";
import { isOnce } from "../automationWords";
import { missionAskSince } from "../missions";
import { deskReadSince, lookRunSince } from "../ownAsks";
import { standItems } from "../taskList";
import { agentSince, GROUP_ORDER, listedIds, ownGroups, listedThreads, ownListOf, type AgentGroup, type GroupId, type GroupRow, type OwnLines, type PhoneAutomation, type PhoneAutomationRun, type PhoneBot, type PhoneBotAsk, type PhoneMission, type PhoneNotices, type PhoneThreadRow } from "./protocol";
import type { Presence } from "./presence";

/** The groups the gathered view carries, in the same order as a single computer's list. */
export const GATHERED_GROUPS: readonly GroupId[] = GROUP_ORDER;

/** A saved computer the gathered view lists: its room and the name this phone keeps for it. */
export type GatheredHost = { room: string; name: string };

/** One computer's rows as they reach the view: the open computer's from its own list, another's from its watcher. */
export type GatherSource = { host: GatheredHost; here: boolean; groups: readonly AgentGroup[] };

/** A row of the gathered list, with the computer it came from; `here` rows belong to the computer this page is open on. */
export type GatheredRow = { host: GatheredHost; here: boolean; row: GroupRow };

/**
 * A gathered group: `count` is every computer's own count added (folded rows too), `rows` every computer's shown rows and `more`
 * every computer's folded rows, each computer's in its own order and merged across computers by where each row stands
 * (`standing`), so no computer's own order or fold is decided twice.
 */
export type GatheredGroup = { group: GroupId; count: number; rows: GatheredRow[]; more: GatheredRow[]; moreAsleep: number };

/** Why another computer's rows are not in the view: still connecting, not connected, or a phone protocol this bundle does not speak. */
export type HostLine = "connecting" | "offline" | "update";

/**
 * Whether `left` stands before `right` in their group: by the keys each row's core wrote (`standing`), which compare as text the
 * way the 태스크 list orders its tasks, so the phone keeps no order of its own. A row from a Mac that predates the key falls back
 * to when it last moved, newest first.
 */
function standsBefore(left: GroupRow, right: GroupRow): boolean {
  if (left.standing !== undefined && right.standing !== undefined) return left.standing < right.standing;
  return movedAt(left) > movedAt(right);
}

/** When a row last moved, the order a Mac that predates `standing` leaves: an agent's state change, a sleeping conversation's sleep. */
function movedAt(row: GroupRow): number {
  return row.kind === "agent" ? (row.changed_at_unix_ms ?? 0) : row.since_unix_ms;
}

/**
 * Every computer's rows, each computer's in the order its core stood them, merged by taking the computer whose next row stands
 * first; rows that stand alike take the earlier computer's first, the open computer's.
 */
function interleave(lists: readonly GatheredRow[][]): GatheredRow[] {
  const next = lists.map(() => 0);
  const out: GatheredRow[] = [];
  for (;;) {
    let pick = -1;
    for (let at = 0; at < lists.length; at++) {
      const head = lists[at]![next[at]!];
      if (head && (pick === -1 || standsBefore(head.row, lists[pick]![next[pick]!]!.row))) pick = at;
    }
    if (pick === -1) return out;
    out.push(lists[pick]![next[pick]!++]!);
  }
}

/** Every group in list order, each joined across every source; a group no computer has is left out. */
export function gatherGroups(sources: readonly GatherSource[]): GatheredGroup[] {
  const gathered: GatheredGroup[] = [];
  for (const id of GATHERED_GROUPS) {
    let count = 0;
    let moreAsleep = 0;
    const rows: GatheredRow[][] = [];
    const more: GatheredRow[][] = [];
    for (const source of sources) {
      const group = source.groups.find((candidate) => candidate.group === id);
      if (!group) continue;
      count += group.count;
      moreAsleep += group.more_asleep ?? 0;
      rows.push(group.rows.map((row) => ({ host: source.host, here: source.here, row })));
      more.push((group.more ?? []).map((row) => ({ host: source.host, here: source.here, row })));
    }
    if (count > 0) gathered.push({ group: id, count, rows: interleave(rows), more: interleave(more), moreAsleep });
  }
  return gathered;
}

/**
 * Another computer's state in the view: null while its rows say the rest, through a short loss too (`link.ts`), else the one line it
 * shows. A computer not heard from yet is connecting, as one lost for longer is; one whose relay announced another phone protocol needs
 * an update, whatever its socket does next.
 */
export function hostLine(presence: Presence | undefined): HostLine | null {
  if (!presence) return "connecting";
  if (presence.protocolMismatch !== undefined) return "update";
  if (!presence.online && (presence.away === undefined || presence.away === "unreachable")) return "offline";
  return presence.gathered && presence.away !== "reconnecting" ? null : "connecting";
}

/** An automation of another computer that stopped for a person: what its row in 내 차례 says, and which page it opens. */
export type GatheredAsk = { id: string; name: string; once: boolean; reason: NonNullable<PhoneAutomation["paused"]>["reason"]; since_unix_ms: number };

/** What a bot's line of 내 차례 draws of the bot that asks: its face and name. */
export type BotFaceOf = Pick<PhoneBot, "id" | "name" | "default" | "look">;

/** What a bot's tile in the 에이전트 tab's bot section draws: its face, its name and its dot (`BotTile`). */
export type BotTileOf = BotFaceOf & Pick<PhoneBot, "turn" | "unread">;

/** A computer's bots as its `bots` frame lists them, in its order, each only with what its tile draws. */
export function botTilesOf(bots: readonly PhoneBot[]): BotTileOf[] {
  return bots.map(({ id, name, default: own, look, turn, unread }) => ({ id, name, default: own, look, turn, unread }));
}

/** A Hide Bot thread's question on a computer, with the bot that asks, as its own list draws it (`BotAskRow`). */
/** `missions`: those its thread's row stands for (`PhoneThreadRow.missions`, mission-147), which its line wears as chips. */
/** `bot` the face its line wears (its asker's, PRD bot-to-bot-talk 5), `room` the bot whose room holds its thread. */
export type GatheredBotAsk = { ask: PhoneBotAsk; bot: BotFaceOf; room: string; missions?: readonly string[] };

/**
 * The questions of the threads `threads` names, in its order, each with its bot, from the `bots` frame's lines (`asks`, or `resting` for
 * the ones the operator read); one whose words or bot the frame does not carry is not kept.
 */
export function botAsksOf(bots: readonly PhoneBot[], lines: readonly PhoneBotAsk[], threads: readonly number[], rows: readonly PhoneThreadRow[] = []): GatheredBotAsk[] {
  return threads.flatMap((thread) => {
    const ask = lines.find((one) => one.thread === thread);
    const room = ask && bots.find((one) => one.id === ask.bot);
    const bot = ask && room && (ask.device_bot ? deviceBotFace(ask.device_bot) : bots.find((one) => one.id === ask.asker) ?? room);
    const missions = rows.find((one) => one.number === thread)?.missions;
    return ask && room && bot ? [{ ask, bot: botFaceOf(bot), room: room.id, ...(missions ? { missions } : {}) }] : [];
  });
}

/** What a bot's line draws of it. */
function botFaceOf(bot: BotFaceOf): BotFaceOf {
  return { id: bot.id, name: bot.name, default: bot.default, look: bot.look };
}

/** A Hide Bot thread's finished reply to read, with the bot that wrote it, as its own list draws it (`BotReadRow`). */
export type GatheredBotRead = { row: PhoneThreadRow; bot: BotFaceOf };

/**
 * The threads `threads` names, in its order, each with its row and bot from the `bots` frame, a bot's lasting conversation by the row
 * that rides with its bot; one the frame does not carry is not kept.
 */
export function botReadsOf(bots: readonly PhoneBot[], rows: readonly PhoneThreadRow[], threads: readonly number[]): GatheredBotRead[] {
  return threads.flatMap((thread) => {
    const row = rows.find((one) => one.number === thread) ?? bots.find((one) => one.conversation?.number === thread)?.conversation?.row;
    const bot = row && bots.find((one) => one.id === row.bot);
    return row && bot ? [{ row, bot: botFaceOf(bot) }] : [];
  });
}

/** The frames a computer's own lines take their words from, as it last sent them; null before each came. */
export type OwnFrames = {
  missions: readonly PhoneMission[] | null;
  automations: readonly PhoneAutomation[] | null;
  bots: { bots: readonly PhoneBot[]; rows: readonly PhoneThreadRow[]; asks?: readonly PhoneBotAsk[]; resting?: readonly PhoneBotAsk[] } | null;
};

/** One kind of a computer's own lines in one group, with what each of its rows draws. */
export type KindRows =
  | { kind: "desk_asks" | "desk_rests"; group: GroupId; rows: GatheredBotAsk[] }
  | { kind: "desk_reads" | "desk_works"; group: GroupId; rows: GatheredBotRead[] }
  | { kind: "automation_asks"; group: GroupId; rows: GatheredAsk[] }
  | { kind: "automation_looks"; group: GroupId; rows: GatheredLook[] }
  | { kind: "mission_asks"; group: GroupId; rows: PhoneMission[] };

/**
 * A computer's own lines as its notice list stands them (`ownListOf`), each with the words its own frame carries; an item whose words
 * its frame does not carry draws no row. The open computer's list and every other computer's in the gathered view read this one rule.
 */
export function ownRowsOf(notices: PhoneNotices | null, frames: OwnFrames): KindRows[] {
  const bots = frames.bots;
  return ownListOf(notices).map((list): KindRows => {
    const { kind, group } = list;
    const threads = listedThreads(list.items);
    const ids = listedIds(list.items);
    switch (kind) {
      case "desk_asks":
        return { kind, group, rows: bots ? botAsksOf(bots.bots, bots.asks ?? [], threads, bots.rows) : [] };
      case "desk_rests":
        return { kind, group, rows: bots ? botAsksOf(bots.bots, bots.resting ?? [], threads, bots.rows) : [] };
      case "desk_reads":
      case "desk_works":
        return { kind, group, rows: bots ? botReadsOf(bots.bots, bots.rows, threads) : [] };
      case "automation_asks":
        return { kind, group, rows: asksOf(frames.automations ?? [], ids) };
      case "automation_looks":
        return { kind, group, rows: looksOf(frames.automations ?? [], ids) };
      case "mission_asks":
        return { kind, group, rows: ids.flatMap((id) => frames.missions?.filter((mission) => mission.id === id) ?? []) };
    }
  });
}

/** When each of an own line's rows began, which it stands by among its group's rows: the desktop's time for the same item (`ownAskSince`). */
function ownRowTimes(own: KindRows): number[] {
  switch (own.kind) {
    case "desk_asks":
    case "desk_rests":
      return own.rows.map(({ ask }) => ask.since_unix_ms);
    case "desk_reads":
      return own.rows.map(({ row }) => deskReadSince(row));
    case "desk_works":
      return own.rows.map(({ row }) => row.moved_at_unix_ms ?? row.last_at_unix_ms);
    case "automation_asks":
      return own.rows.map((ask) => ask.since_unix_ms);
    case "automation_looks":
      return own.rows.map((look) => lookRunSince(look.records.find((record): record is PhoneAutomationRun & { kind: "run" } => record.kind === "run" && record.number === look.look_run)));
    case "mission_asks":
      return own.rows.map(missionAskSince);
  }
}

/** The time a row of `group` stands by when own lines stand among it, the desktop's for the same row (`standItems`): in 쉬는 중 the time it shows, in 내 차례 its request's. */
function rowStandsBy(group: GroupId, row: GroupRow): number | null | undefined {
  if (row.kind === "sleeping") return group === "seen" ? row.since_unix_ms : null;
  return group === "seen" ? agentSince(row) : row.request_since_unix_ms;
}

/** A run of a group's lines in the order drawn: agent rows, or one source's own lines of one kind. */
export type LineRun<R, O> = { rows: R[] } | { own: O };

/**
 * A group's rows with its own lines stood among them by the desktop 태스크 list's rule (`standItems`, operator decision 2026-12-07),
 * cut into runs so each run draws with its own part: the rows keep the core's order, and own lines that stand next to each other and
 * come from one source (`owns`, a kind of one computer) stay one run. `shown` says how many rows are open while the group is folded
 * (`rowsShown`); what stands after the last open row folds with them, an own line too, and with no row open everything folds, as the
 * desktop's 쉬는 중 folds its items with its tasks; `folded` counts it all for `더 보기 N`.
 */
export function groupLines<R, O extends { own: KindRows }>(group: GroupId, rows: readonly R[], owns: readonly O[], rowOf: (row: R) => GroupRow, shown?: number): { runs: LineRun<R, O>[]; folded: number } {
  const units = owns.flatMap(({ own }, source) => ownRowTimes(own).map((since, index) => ({ source, index, since })));
  const lines = standItems(group === "seen" ? "resting" : group, rows, units, (row) => rowStandsBy(group, rowOf(row)), (unit) => unit.since);
  // With every row open nothing folds; else the lines up to the last open row stay, none at all with no row open.
  let open = lines.length;
  if (shown === 0) open = 0;
  else if (shown !== undefined && shown < rows.length) {
    let seen = 0;
    open = lines.findIndex((line) => "row" in line && ++seen === shown) + 1;
  }
  const runs: LineRun<R, O>[] = [];
  const picked: number[][] = [];
  for (const line of lines.slice(0, open)) {
    const last = runs.at(-1);
    if ("row" in line) {
      if (last && "rows" in last) last.rows.push(line.row);
      else runs.push({ rows: [line.row] });
      continue;
    }
    const { source, index } = line.item;
    if (last && "own" in last && last.own === owns[source]) picked.at(-1)!.push(index);
    else {
      runs.push({ own: owns[source]! });
      picked.push([index]);
    }
  }
  let next = 0;
  return {
    runs: runs.map((run) => {
      if ("rows" in run) return run;
      const indexes = picked[next++]!;
      return { own: { ...run.own, own: { ...run.own.own, rows: indexes.map((index) => run.own.own.rows[index]) } as KindRows } };
    }),
    folded: lines.length - open,
  };
}

/**
 * How many of a group's rows stand open, every one when undefined. 쉬는 중 is folded whole or not at all, as this phone keeps it
 * (`rest`, `useRestFold`), whatever the core folds for the desktop; any other group a computer from before the task rule folded
 * (`more`) shows its first rows until its `더 보기` was pressed (`opened`).
 */
export function rowsShown(group: { group: GroupId; rows: readonly unknown[]; more?: readonly unknown[] }, rest: boolean, opened: boolean): number | undefined {
  if (group.group === "seen") return rest ? undefined : 0;
  return opened || !group.more?.length ? undefined : group.rows.length;
}

/** A run of own lines' key in its list: its kind and its first row's id, which no other run of the list starts with. */
export function ownRunKey(own: KindRows): string {
  const first = own.rows[0];
  if (!first) return own.kind;
  const id = "ask" in first ? first.ask.id : "row" in first ? first.row.number : first.id;
  return `${own.kind}|${id}`;
}

/** Each kind of own lines with how many rows it draws (`ownRowsOf`). */
/**
 * How many of a computer's 내 차례 items its core counts (`needs_you`) that its frames did not carry to the phone (mission-135,
 * operator decision 2026-12-07): the count less the agents its agents frame counts there and the own lines drawn there; none
 * before both its list and its agents frame came.
 */
export function turnBeyond(notices: PhoneNotices | null, groups: readonly AgentGroup[] | null, own: readonly KindRows[]): number {
  if (!notices || !groups) return 0;
  const agents = groups.find((group) => group.group === "needs_you")?.count ?? 0;
  const lines = own.reduce((sum, rows) => sum + (rows.group === "needs_you" ? rows.rows.length : 0), 0);
  return Math.max(0, notices.needs_you - agents - lines);
}

/** The groups a list draws: those of `ids` and of the own `lines`, with 내 차례 while its core counts items beyond the frames. */
export function drawnGroups(ids: readonly GroupId[], lines: readonly OwnLines[], beyond: number): GroupId[] {
  return ownGroups(beyond > 0 && !ids.includes("needs_you") ? ["needs_you", ...ids] : ids, lines);
}

export function ownLinesOf(rows: readonly KindRows[]): OwnLines[] {
  return rows.map((own) => ({ kind: own.kind, group: own.group, count: own.rows.length }));
}

/** The automations of `asks` that are paused, as its own list draws them (`AutomationAskRows`): the notice list names an automation that stopped for a person, and its pause says why; the rest is not kept. */
export function asksOf(automations: readonly PhoneAutomation[], asks: readonly string[]): GatheredAsk[] {
  return asks.flatMap((id) => {
    const automation = automations.find((candidate) => candidate.id === id);
    return automation?.paused ? [{ id, name: automation.name, once: isOnce(automation), reason: automation.paused.reason, since_unix_ms: automation.paused.at_unix_ms }] : [];
  });
}

/** A once automation of another computer whose run ended (mission-104 S-5): its name and the run its 내 차례 line words. */
export type GatheredLook = Pick<PhoneAutomation, "id" | "name" | "look_run" | "records">;

/** The automations a computer's `looks` names, each with only the run its line says; the rest is not kept. */
export function looksOf(automations: readonly PhoneAutomation[], looks: readonly string[]): GatheredLook[] {
  return looks.flatMap((id) => {
    const automation = automations.find((candidate) => candidate.id === id);
    if (!automation) return [];
    const records = automation.records.filter((record) => record.kind === "run" && record.number === automation.look_run);
    return [{ id, name: automation.name, look_run: automation.look_run, records }];
  });
}

/**
 * The open computer's own line in the gathered view: none once its list arrived (its rows say the rest, dimmed while it is out of
 * reach), else connecting or out of reach, so a page opened on a computer that is off still gathers the others (B62).
 */
export function hereLine(listed: boolean, unreachable: boolean): HostLine | null {
  if (listed) return null;
  return unreachable ? "offline" : "connecting";
}

/**
 * The name a gathered row's computer chip shows, or none: a row names its computer only while the list mixes rows of two computers or
 * more, folded rows and each computer's own lines (asks, missions, results, bot questions) included, since in a list of one
 * computer's rows the name tells nothing (operator decision 2026-12-04). One rule for every row the gathered view draws.
 */
export function computerChip(rows: Iterable<{ host: GatheredHost }>): (host: GatheredHost) => string | undefined {
  const rooms = new Set<string>();
  for (const { host } of rows) rooms.add(host.room);
  return rooms.size > 1 ? (host) => host.name : () => undefined;
}

/** Only a watcher's list of the groups the view carries: the rest of a computer's list is never kept. */
export function gatheredOf(groups: readonly AgentGroup[]): AgentGroup[] {
  return groups.filter((group) => GATHERED_GROUPS.includes(group.group));
}

/**
 * Whether the agents tab shows every computer (`all`) or the open one alone (`one`): one when the address says so, which a press on
 * a computer's chip writes, else all, so the gathered view is the list a phone paired with two computers or more returns to.
 */
export function listScopeOf(query: URLSearchParams): "all" | "one" {
  return query.has("one") ? "one" : "all";
}
