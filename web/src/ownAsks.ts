// An item that is its own line of a list, with no agent row to carry it.
// In Needs You it is what waits on the operator: a mission's (PRD
// mission-node-simple D-19, B14), an automation stopped for a person to fix
// (PRD automations D-12, B23), or a Hide Bot thread that asks (PRD
// hide-bot-threads D-29, B54), or a connection request that waits for approval
// or refusal (PRD external-connections B21). In 읽을 것 it is a once automation whose run
// ended and waits to be opened (mission-104 S-4), a result to read rather
// than the operator's turn (operator decision 2026-12-03), or a Hide Bot
// thread whose finished reply no window has read, a session whose parent is
// its bot (mission-132 bot-reads). In 작업 중 it is a Hide Bot thread at work,
// its one row for itself and the sessions it started, which have no row of
// their own (operator decision 2026-12-11, `listedWorks`). The device's
// scope names those, counts each in its group's number and says which group
// that is (`own_groups`), and each item carries that group, so each list
// that draws the number draws these rows with its agents. In the
// 태스크 list's 쉬는 중 it is an automation's run the operator looked at
// after it came to Needs You or 읽을 것 (`automation_rest`), or a Hide Bot
// thread's line the operator read, each where the core's one notice list
// says it rests (`listedRests`, `notices.ts`).

import { missionNumber, type MissionAsk } from "./missions";
import type { MessageKey } from "./i18n/catalogs";
import { tileDevices } from "./devices";
import type { ConnectionRequestLine, OwnGroup, OwnGroups, PeerUpdateLine } from "./agentScope";
import type { Automation, AutomationPauseReason, AutomationRecord, AutomationRun, AutomationsSection, DeskCardKind, DeskThreadAsk, DeskThreadRow, DeskThreadsSection, Device, SnapshotRest } from "./snapshot";
import { threadRow } from "./deskThreads";
import { HOLD } from "./threadChildWork";
import { restingOn, threadsAtWorkOn, type Notices } from "./notices";

/** An automation stopped for a person to fix (B23): why, since when, and the machine that runs it. */
export type AutomationAsk = { automation: Automation; reason: AutomationPauseReason; since_unix_ms: number; device_id: string };

/** A once automation whose run ended (S-4): the run (`look_run`), with the agent's answer, when it ended, and the machine that runs it. */
export type AutomationLook = { automation: Automation; run: Extract<AutomationRecord, { kind: "run" }> | null; since_unix_ms: number; device_id: string };

/** A Hide Bot thread that asks (D-29): its first post as the title, what it asks, since when, and the machine that runs Hide Bot. */
export type DeskAsk = DeskThreadAsk & { device_id: string };

/**
 * A Hide Bot thread's row as its own line, in the group the core stands it in: its finished reply no window has read
 * (mission-132 bot-reads), since that reply came, or at work, since it last moved; its row as the section carries it, and
 * the machine that runs Hide Bot.
 */
export type DeskThreadLine = { thread: number; row: DeskThreadRow; since_unix_ms: number; device_id: string };

/** A connection request that waits for the operator (B21), and the core's machine, where it is approved. */
export type ConnectionAsk = ConnectionRequestLine & { device_id: string };

/** A paired machine's failed update (issue 3786): `peer` is that machine, `device_id` the core's machine whose list holds the line. */
export type PeerUpdateAsk = Omit<PeerUpdateLine, "device_id"> & { peer: string; device_id: string };

/**
 * Each item but a resting one carries the group its scope's core counts it in (`own_groups`); a resting one, an
 * automation's run looked at or a Hide Bot thread's line read (group null), is in no group and stands in 쉬는 중.
 */
export type OwnAsk =
  | { kind: "mission"; ask: MissionAsk; group: OwnGroup }
  | { kind: "automation"; ask: AutomationAsk; group: OwnGroup }
  | { kind: "automation_look"; ask: AutomationLook; group: OwnGroup }
  | { kind: "automation_rest"; ask: AutomationLook }
  | { kind: "desk"; ask: DeskAsk; group: OwnGroup | null }
  | { kind: "desk_thread"; ask: DeskThreadLine; group: OwnGroup }
  | { kind: "connection"; ask: ConnectionAsk; group: OwnGroup }
  | { kind: "peer_update"; ask: PeerUpdateAsk; group: OwnGroup };

/** The items of a scope whose core published `groups`; none before a scope is published, since its lists name them. */
export function missionOwnAsks(groups: OwnGroups | undefined, asks: readonly MissionAsk[]): OwnAsk[] {
  return groups ? asks.map((ask) => ({ kind: "mission", ask, group: groups.mission_asks })) : [];
}

/** The connection requests `devices`' scopes list, in their order; only the core's machine lists any. */
export function connectionAsks(devices: readonly Device[]): ConnectionAsk[] {
  return devices.flatMap((device) => (device.agent_scope.connection_requests ?? []).map((request) => ({ ...request, device_id: device.id })));
}

/** The failed updates of paired machines `devices`' scopes list, in their order; only the core's machine lists any. */
export function peerUpdateAsks(devices: readonly Device[]): PeerUpdateAsk[] {
  return devices.flatMap((device) => (device.agent_scope.peer_updates ?? []).map(({ device_id, ...line }) => ({ ...line, peer: device_id, device_id: device.id })));
}

/** The failed updates' lines, none under a core that names no group for them. */
export function peerUpdateOwnAsks(groups: OwnGroups | undefined, asks: readonly PeerUpdateAsk[]): OwnAsk[] {
  const group = groups?.peer_updates;
  return group ? asks.map((ask) => ({ kind: "peer_update", ask, group })) : [];
}

/** The connection requests' lines, none under a core that names no group for them. */
export function connectionOwnAsks(groups: OwnGroups | undefined, asks: readonly ConnectionAsk[]): OwnAsk[] {
  const group = groups?.connection_requests;
  return group ? asks.map((ask) => ({ kind: "connection", ask, group })) : [];
}

export function automationOwnAsks(groups: OwnGroups | undefined, asks: readonly AutomationAsk[], looks: readonly AutomationLook[] = []): OwnAsk[] {
  if (!groups) return [];
  return [...asks.map((ask): OwnAsk => ({ kind: "automation", ask, group: groups.automation_asks })), ...looks.map((ask): OwnAsk => ({ kind: "automation_look", ask, group: groups.automation_looks }))];
}

/** A Hide Bot thread's lines: those that ask, and those to read, which a core before them names no group for. */
export function deskOwnAsks(groups: OwnGroups | undefined, asks: readonly DeskAsk[], reads: readonly DeskThreadLine[] = []): OwnAsk[] {
  if (!groups) return [];
  const read = groups.desk_reads;
  return [...asks.map((ask): OwnAsk => ({ kind: "desk", ask, group: groups.desk_asks })), ...(read ? reads.map((ask): OwnAsk => ({ kind: "desk_thread", ask, group: read })) : [])];
}

/** The group the core counts it in; null for a resting item, which stands in no group's band. */
export function ownAskGroup(own: OwnAsk): OwnGroup | null {
  return own.kind === "automation_rest" ? null : own.group;
}

/** When it began to wait, which orders it among the unread asks. */
export function ownAskSince(own: OwnAsk): number {
  return own.ask.since_unix_ms;
}

export function ownAskDevice(own: OwnAsk): string {
  return own.kind === "mission" ? own.ask.mission.device_id : own.ask.device_id;
}

/**
 * Where a Needs You list's own asks stand among its rows, the one rule the
 * 태스크 list and the sidebar draw by (operator decision 2026-11-08): device
 * by device, `frontId`'s first, as its rows already stand; inside a device an
 * own ask stands among the rows by when it began to wait (`standByTime`,
 * operator decision 2026-11-14). An ask waits since its request, the core's
 * own key. The rows keep their own order.
 */
export function standOwnAsks<T>(rows: readonly T[], asks: readonly OwnAsk[], frontId: string, deviceOf: (row: T) => string, waitSince: (row: T) => number | null): Array<{ own: OwnAsk } | { row: T }> {
  return standByDevice(rows, asks, frontId, deviceOf, (mine, held) => standByTime(mine, held, waitSince, ownAskSince));
}

/**
 * `standOwnAsks`' device cut with the stand inside a device given (`stand`): device by device, `frontId`'s first, each device's
 * rows and own asks stood by `stand`, which the 태스크 list's bands give as `standItems`.
 */
export function standByDevice<T>(rows: readonly T[], asks: readonly OwnAsk[], frontId: string, deviceOf: (row: T) => string, stand: (rows: readonly T[], asks: readonly OwnAsk[]) => Array<{ item: OwnAsk } | { row: T }>): Array<{ own: OwnAsk } | { row: T }> {
  const devices = [...new Set([frontId, ...rows.map(deviceOf), ...asks.map(ownAskDevice)])];
  return devices.flatMap((device) =>
    stand(rows.filter((row) => deviceOf(row) === device), asks.filter((own) => ownAskDevice(own) === device))
      .map((line) => ("item" in line ? { own: line.item } : line)),
  );
}

/**
 * `items` among `rows` by time, newest first, the rows keeping their order: before each row stand the items left that are
 * newer than the time the row stands by (`rowSince`), with `ties` those of its own time too; a row that stands by no time
 * lets every item left stand first, and the items no row stood after go last.
 */
export function standByTime<R, I>(rows: readonly R[], items: readonly I[], rowSince: (row: R) => number | null | undefined, itemSince: (item: I) => number, ties = false): Array<{ item: I } | { row: R }> {
  const waiting = [...items].sort((a, b) => itemSince(b) - itemSince(a));
  const out: Array<{ item: I } | { row: R }> = [];
  let next = 0;
  for (const row of rows) {
    // Read only while an item is left to place, as a row's time may cost a lookup.
    while (next < waiting.length && newer(itemSince(waiting[next]!), rowSince(row) ?? -Infinity, ties)) out.push({ item: waiting[next++]! });
    out.push({ row });
  }
  for (const item of waiting.slice(next)) out.push({ item });
  return out;
}

function newer(item: number, row: number, ties: boolean): boolean {
  return ties ? item >= row : item > row;
}

/** The project it stands under in 프로젝트별: a mission's; an automation's or Hide Bot's none, since it is the machine's own work. */
export function ownAskProject(own: OwnAsk): string | null {
  return own.kind === "mission" ? own.ask.mission.workspace_id : null;
}

export function ownAskKey(own: OwnAsk): string {
  if (own.kind === "mission") return `mission:${own.ask.mission.id}`;
  if (own.kind === "desk") return `desk:${own.ask.thread}`;
  if (own.kind === "desk_thread") return `desk_thread:${own.ask.thread}`;
  // The request, so a newer one of the name draws its own row and a menu opened on the old one closes with it.
  if (own.kind === "connection") return `connection:${own.ask.id}`;
  if (own.kind === "peer_update") return `peer_update:${own.ask.peer}`;
  return `${own.kind}:${own.ask.automation.id}`;
}

/**
 * The automations `ids` names (a scope's `automation_asks`) on `deviceId`, in
 * its order, from this core's automations; one this window's core does not
 * keep, or one no longer stopped for a person, is left out.
 */
export function automationAsks(section: AutomationsSection | null, ids: readonly string[], deviceId: string): AutomationAsk[] {
  if (!section || ids.length === 0) return [];
  const byId = new Map(section.items.map((automation) => [automation.id, automation]));
  return ids.flatMap((id): AutomationAsk[] => {
    const automation = byId.get(id);
    const paused = automation?.paused;
    if (!automation || !paused || paused.reason === "operator") return [];
    return [{ automation, reason: paused.reason, since_unix_ms: paused.at_unix_ms, device_id: deviceId }];
  });
}

/**
 * The Hide Bot threads `ids` names (a scope's `desk_asks`) on `deviceId`, in
 * its order, with the words `desk_threads.asks` holds for each; one this
 * window's section no longer carries is left out.
 */
export function deskAsks(section: DeskThreadsSection | null, ids: readonly number[], deviceId: string): DeskAsk[] {
  if (!section || ids.length === 0) return [];
  const byThread = new Map(section.asks.map((ask) => [ask.thread, ask]));
  return ids.flatMap((id): DeskAsk[] => {
    const ask = byThread.get(id);
    return ask ? [{ ...ask, device_id: deviceId }] : [];
  });
}

/**
 * The Hide Bot threads `ids` names (a scope's `desk_reads`) on `deviceId`, in its order, each with its row as the
 * section carries it; one this window's section no longer carries is left out.
 */
/** When a thread's finished reply came, which a line to read stands by: its last reply's time, else its last post's; a mission's end it has to read when later (mission-147). */
export function deskReadSince(row: Pick<DeskThreadRow, "last_reply_at_unix_ms" | "last_at_unix_ms" | "ended_at_unix_ms">): number {
  return Math.max(row.last_reply_at_unix_ms ?? row.last_at_unix_ms, row.ended_at_unix_ms ?? 0);
}

export function deskReads(section: DeskThreadsSection | null, ids: readonly number[], deviceId: string): DeskThreadLine[] {
  if (!section || ids.length === 0) return [];
  return ids.flatMap((id): DeskThreadLine[] => {
    const row = threadRow(id, section);
    return row ? [{ thread: id, row, since_unix_ms: deskReadSince(row), device_id: deviceId }] : [];
  });
}

/** The Hide Bot threads to read `frontId`'s tile counts (`tileDevices`), which the sidebar's 읽을 것 lists while it is in front. */
export function frontDeskReads(rest: SnapshotRest | null, section: DeskThreadsSection | null, frontId: string): DeskThreadLine[] {
  return tileDevices(rest, frontId).flatMap((device) => deskReads(section, device.agent_scope.desk_reads ?? [], device.id));
}

/** The Hide Bot asks `frontId`'s tile counts (`tileDevices`), which the sidebar's 내 차례 lists while it is in front. */
export function frontDeskAsks(rest: SnapshotRest | null, section: DeskThreadsSection | null, frontId: string): DeskAsk[] {
  return devicesDeskAsks(tileDevices(rest, frontId), section);
}

function devicesDeskAsks(devices: readonly Device[], section: DeskThreadsSection | null): DeskAsk[] {
  return devices.flatMap((device) => deskAsks(section, device.agent_scope.desk_asks ?? [], device.id));
}

const CARD_ASK: Record<DeskCardKind, MessageKey> = {
  command: "desk.ask.command",
  edit: "desk.ask.edit",
  read: "desk.ask.read",
  other: "desk.ask.other",
};

/** What a Hide Bot line asks, as far as its words go: a session's pane is not one of them, so a phone, which gets none, words it too. */
export type DeskAskWords =
  | Extract<DeskThreadAsk["ask"], { kind: "approval" | "question" | "bot" | "mission" }>
  | Omit<Extract<DeskThreadAsk["ask"], { kind: "session" }>, "pane_id">;

/** The second line of a bot's ask, `배포 점검 · 서명 키를 새로 만들까요?`: its bot's name, then what it asks. */
export function askBotLine(ask: { ask: DeskAskWords }, bot: { name: string } | null, t: (key: MessageKey) => string): string {
  const line = deskAskLine(ask, t);
  return bot ? `${bot.name} · ${line}` : line;
}

/** The item a Hide Bot line is named after (`desk:<thread>:<item>`): the waiting card's, or the reply read as a question. */
export function deskAskItem(id: string): number | null {
  const item = /^desk:\d+:(\d+)$/.exec(id)?.[1];
  return item === undefined ? null : Number(item);
}

export function deskAskLine(ask: { ask: DeskAskWords }, t: (key: MessageKey) => string): string {
  switch (ask.ask.kind) {
    case "approval":
      return t(CARD_ASK[ask.ask.card]);
    case "session": {
      // A stop on a screen only a person ends is said by what stopped it, as the session's row says it (with-hide/hide
      // issue 3841); a letter it left unanswered carries no line of its own: the session's name says who waits.
      // A prompt that left no words (a native approval) is said by what it waits on (mission-147).
      const line = ask.ask.subject?.cause === "screen" ? t(`agents.screen.${ask.ask.subject.asks}`) : ask.ask.line || (ask.ask.asks ? t(HOLD[ask.ask.asks]) : "");
      return line ? `${ask.ask.name} · ${line}` : ask.ask.name;
    }
    case "question":
    case "bot":
      return ask.ask.line;
    case "mission":
      // `M140 · 바깥 파일을 어디까지 보여 줄까요?`, or `미션이 묻는 것` for a gate, a merge or a raise, which the thread's card shows.
      return `${missionNumber(ask.ask.mission) ?? ask.ask.title} · ${ask.ask.line ?? t("desk.thread.mission.asks")}`;
  }
}

/** When a once automation's result came, which its line stands by: its run's end, else its start, else none known. */
export function lookRunSince(run: Pick<AutomationRun, "started_at_unix_ms" | "ended_at_unix_ms"> | null | undefined): number {
  return run ? (run.ended_at_unix_ms ?? run.started_at_unix_ms) : 0;
}

/**
 * The once automations `ids` names (a scope's `automation_looks`) on
 * `deviceId`, in its order, from this core's automations, each with the run
 * that waits to be opened; one this window's core does not keep, or whose run
 * no longer waits, is left out.
 */
export function automationLooks(section: AutomationsSection | null, ids: readonly string[], deviceId: string): AutomationLook[] {
  if (!section || ids.length === 0) return [];
  const byId = new Map(section.items.map((automation) => [automation.id, automation]));
  return ids.flatMap((id): AutomationLook[] => {
    const automation = byId.get(id);
    if (!automation || automation.look_run === undefined) return [];
    const run = automation.records.find((record): record is Extract<AutomationRecord, { kind: "run" }> => record.kind === "run" && record.number === automation.look_run) ?? null;
    return [{ automation, run, since_unix_ms: lookRunSince(run), device_id: deviceId }];
  });
}

/**
 * What rests in the 태스크 list's 쉬는 중 on `deviceId`, in the core's order, as the notice list says (`restingOn`): each
 * automation's last run the operator looked at after it came to Needs You or 읽을 것, and each Hide Bot line the
 * operator read, as a read session row rests (operator 2026-12-04), in no group; the words are the sections'. An item
 * whose automation, ended run or line this window's section no longer holds is left out.
 */
type EndedRun = Extract<AutomationRecord, { kind: "run" }> & { ended_at_unix_ms: number };

export function listedRests(notices: Notices, section: AutomationsSection | null, threads: DeskThreadsSection | null, deviceId: string): OwnAsk[] {
  return restingOn(notices, deviceId).flatMap((item): OwnAsk[] => {
    const place = item.place;
    if (place.kind === "automation") {
      const automation = section?.items.find((one) => one.id === place.id);
      // The core rests only a run that ended, so it rests since its end.
      const run = automation?.records.find((record): record is EndedRun => record.kind === "run" && record.number === place.run && record.ended_at_unix_ms !== undefined);
      return automation && run ? [{ kind: "automation_rest", ask: { automation, run, since_unix_ms: run.ended_at_unix_ms, device_id: deviceId } }] : [];
    }
    if (place.kind === "bot") {
      const ask = threads?.resting?.find((one) => one.thread === place.thread);
      return ask ? [{ kind: "desk", ask: { ...ask, device_id: deviceId }, group: null }] : [];
    }
    return [];
  });
}

/**
 * The Hide Bot threads at work on `deviceId`, each its one row in the 태스크 list's 작업 중, for itself and every session it
 * started, which have no row of their own (operator decision 2026-12-11), where and in the order the notice list stands them
 * (`threadsAtWorkOn`), each since it or a mission it stands for last moved (`moved_at_unix_ms`); a thread whose row this window's section no longer
 * carries is left out.
 */
export function listedWorks(notices: Notices, threads: DeskThreadsSection | null, deviceId: string): OwnAsk[] {
  return threadsAtWorkOn(notices, deviceId).flatMap((item): OwnAsk[] => {
    const row = item.place.kind === "bot" ? threadRow(item.place.thread, threads) : null;
    return row ? [{ kind: "desk_thread", ask: { thread: row.number, row, since_unix_ms: row.moved_at_unix_ms ?? row.last_at_unix_ms, device_id: deviceId }, group: item.group }] : [];
  });
}

/** The once lines `frontId`'s tile counts (`tileDevices`), which the sidebar's 내 차례 lists while it is in front. */
export function frontLooks(rest: SnapshotRest | null, section: AutomationsSection | null, frontId: string): AutomationLook[] {
  return devicesLooks(tileDevices(rest, frontId), section);
}

function devicesLooks(devices: readonly Device[], section: AutomationsSection | null): AutomationLook[] {
  return devices.flatMap((device) => automationLooks(section, device.agent_scope.automation_looks ?? [], device.id));
}

/** An item's line as a press reads it: its kind and what it asks, whatever group it stands in. */
export type OwnAskPress = { kind: "mission"; ask: MissionAsk } | { kind: "automation"; ask: AutomationAsk } | { kind: "automation_look" | "automation_rest"; ask: AutomationLook } | { kind: "desk"; ask: DeskAsk } | { kind: "desk_thread"; ask: DeskThreadLine } | { kind: "connection"; ask: ConnectionAsk } | { kind: "peer_update"; ask: PeerUpdateAsk };

/** The id a sidebar line of `own` is numbered by (⌥n, `numbering.ts`), apart from every pane id. */
export function ownAskRowId(own: OwnAsk): string {
  return `ask:${ownAskKey(own)}`;
}

/** What pressing an item's line does, the one place its row and its ⌥n read it: a mission or an automation opens on its screen, a once automation's on the run it asks to look at, a Hide Bot thread, asking, to read or at work, on its replies, the keyboard in the reply box, a connection request in Settings › 외부 연결, where it is approved, and a paired machine's failed update on that machine's screen, whose `?` asks again. */
export function pressOwnAsk(actions: Pick<import("./actions").Actions, "openMission" | "openAutomation" | "openDeskThread" | "openSettings" | "showScreen">, own: OwnAskPress): void {
  switch (own.kind) {
    case "mission":
      return actions.openMission(own.ask.mission.id);
    case "automation":
      return actions.openAutomation(own.ask.automation.id);
    case "automation_look":
    case "automation_rest":
      return actions.openAutomation(own.ask.automation.id, own.ask.run?.number ?? own.ask.automation.look_run ?? null);
    case "desk":
    case "desk_thread":
      return actions.openDeskThread(own.ask.thread, undefined, { reply: true });
    case "connection":
      return actions.openSettings("externalTools");
    case "peer_update":
      return actions.showScreen(own.ask.peer);
  }
}
