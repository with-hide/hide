// An item that is its own line of a list, with no agent row to carry it.
// In Needs You it is what waits on the operator: a mission's (PRD
// mission-node-simple D-19, B14), an automation stopped for a person to fix
// (PRD automations D-12, B23), or a Hide Bot thread that asks (PRD
// hide-bot-threads D-29, B54), or a connection request that waits for approval
// or refusal (PRD external-connections B21). In 읽을 것 it is a once automation whose run
// ended and waits to be opened (mission-104 S-4), a result to read rather
// than the operator's turn (operator decision 2026-12-03), or a Hide Bot
// thread whose finished reply no window has read, a session whose parent is
// its bot (mission-132 bot-reads). The device's
// scope names those, counts each in its group's number and says which group
// that is (`own_groups`), and each item carries that group, so each list
// that draws the number draws these rows with its agents. In the
// 태스크 list's 쉬는 중 it is an automation's run the operator looked at
// after it came to Needs You or 읽을 것 (`automation_rest`), which the list
// reads from the automation's records, or a Hide Bot thread's line the
// operator read (`deskRests`), which the core keeps.

import { isOnce } from "./automationWords";
import type { MissionAsk } from "./missions";
import type { MessageKey } from "./i18n/catalogs";
import { tileDevices } from "./devices";
import type { ConnectionRequestLine, OwnGroup, OwnGroups } from "./agentScope";
import type { Automation, AutomationPauseReason, AutomationRecord, AutomationsSection, DeskCardKind, DeskThreadAsk, DeskThreadRow, DeskThreadsSection, Device, SnapshotRest } from "./snapshot";
import { threadRow } from "./deskThreads";

/** An automation stopped for a person to fix (B23): why, since when, and the machine that runs it. */
export type AutomationAsk = { automation: Automation; reason: AutomationPauseReason; since_unix_ms: number; device_id: string };

/** A once automation whose run ended (S-4): the run (`look_run`), with the agent's answer, when it ended, and the machine that runs it. */
export type AutomationLook = { automation: Automation; run: Extract<AutomationRecord, { kind: "run" }> | null; since_unix_ms: number; device_id: string };

/** A Hide Bot thread that asks (D-29): its first post as the title, what it asks, since when, and the machine that runs Hide Bot. */
export type DeskAsk = DeskThreadAsk & { device_id: string };

/**
 * A Hide Bot thread whose finished reply no window has read (mission-132 bot-reads): its row as the section carries it,
 * when that reply came, and the machine that runs Hide Bot.
 */
export type DeskRead = { thread: number; row: DeskThreadRow; since_unix_ms: number; device_id: string };

/** A connection request that waits for the operator (B21), and the core's machine, where it is approved. */
export type ConnectionAsk = ConnectionRequestLine & { device_id: string };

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
  | { kind: "desk_read"; ask: DeskRead; group: OwnGroup }
  | { kind: "connection"; ask: ConnectionAsk; group: OwnGroup };

/** The items of a scope whose core published `groups`; none before a scope is published, since its lists name them. */
export function missionOwnAsks(groups: OwnGroups | undefined, asks: readonly MissionAsk[]): OwnAsk[] {
  return groups ? asks.map((ask) => ({ kind: "mission", ask, group: groups.mission_asks })) : [];
}

/** The connection requests `devices`' scopes list, in their order; only the core's machine lists any. */
export function connectionAsks(devices: readonly Device[]): ConnectionAsk[] {
  return devices.flatMap((device) => (device.agent_scope.connection_requests ?? []).map((request) => ({ ...request, device_id: device.id })));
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
export function deskOwnAsks(groups: OwnGroups | undefined, asks: readonly DeskAsk[], reads: readonly DeskRead[] = []): OwnAsk[] {
  if (!groups) return [];
  const read = groups.desk_reads;
  return [...asks.map((ask): OwnAsk => ({ kind: "desk", ask, group: groups.desk_asks })), ...(read ? reads.map((ask): OwnAsk => ({ kind: "desk_read", ask, group: read })) : [])];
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
 * own ask stands among the rows by when it began to wait, newest first
 * (operator decision 2026-11-14). An ask waits since its request, the core's
 * own key; a row that waits since no time (`waitSince` null, a block) lets
 * every own ask stand first. The rows keep their own order.
 */
export function standOwnAsks<T>(rows: readonly T[], asks: readonly OwnAsk[], frontId: string, deviceOf: (row: T) => string, waitSince: (row: T) => number | null): Array<{ own: OwnAsk } | { row: T }> {
  const devices = [...new Set([frontId, ...rows.map(deviceOf), ...asks.map(ownAskDevice)])];
  return devices.flatMap((device) => {
    const waiting = asks.filter((own) => ownAskDevice(own) === device).sort((a, b) => ownAskSince(b) - ownAskSince(a));
    const out: Array<{ own: OwnAsk } | { row: T }> = [];
    let next = 0;
    for (const row of rows.filter((row) => deviceOf(row) === device)) {
      // Read only while an ask is left to place, as the core's rows carry no wait otherwise.
      while (next < waiting.length && ownAskSince(waiting[next]!) > (waitSince(row) ?? -Infinity)) out.push({ own: waiting[next++]! });
      out.push({ row });
    }
    for (const own of waiting.slice(next)) out.push({ own });
    return out;
  });
}

/** The project it stands under in 프로젝트별: a mission's; an automation's or Hide Bot's none, since it is the machine's own work. */
export function ownAskProject(own: OwnAsk): string | null {
  return own.kind === "mission" ? own.ask.mission.workspace_id : null;
}

export function ownAskKey(own: OwnAsk): string {
  if (own.kind === "mission") return `mission:${own.ask.mission.id}`;
  if (own.kind === "desk") return `desk:${own.ask.thread}`;
  if (own.kind === "desk_read") return `desk_read:${own.ask.thread}`;
  // The request, so a newer one of the name draws its own row and a menu opened on the old one closes with it.
  if (own.kind === "connection") return `connection:${own.ask.id}`;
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
 * The Hide Bot lines the operator read (`desk_threads.resting`), resting in the 태스크 list's 쉬는 중 on the machine
 * that runs Hide Bot as a read session row does (operator 2026-12-04), in no group.
 */
export function deskRests(section: DeskThreadsSection | null, deviceId: string): OwnAsk[] {
  return (section?.resting ?? []).map((ask) => ({ kind: "desk", ask: { ...ask, device_id: deviceId }, group: null }));
}

/**
 * The Hide Bot threads `ids` names (a scope's `desk_reads`) on `deviceId`, in its order, each with its row as the
 * section carries it; one this window's section no longer carries is left out.
 */
export function deskReads(section: DeskThreadsSection | null, ids: readonly number[], deviceId: string): DeskRead[] {
  if (!section || ids.length === 0) return [];
  return ids.flatMap((id): DeskRead[] => {
    const row = threadRow(id, section);
    return row ? [{ thread: id, row, since_unix_ms: row.last_reply_at_unix_ms ?? row.last_at_unix_ms, device_id: deviceId }] : [];
  });
}

/** The Hide Bot threads to read `frontId`'s tile counts (`tileDevices`), which the sidebar's 읽을 것 lists while it is in front. */
export function frontDeskReads(rest: SnapshotRest | null, section: DeskThreadsSection | null, frontId: string): DeskRead[] {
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
  | Extract<DeskThreadAsk["ask"], { kind: "approval" | "question" | "bot" }>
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
    case "session":
      return `${ask.ask.name} · ${ask.ask.line}`;
    case "question":
    case "bot":
      return ask.ask.line;
  }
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
    return [{ automation, run, since_unix_ms: run ? (run.ended_at_unix_ms ?? run.started_at_unix_ms) : 0, device_id: deviceId }];
  });
}

/**
 * Whether a run is told in a bot alone (PRD bot-automation D-18, B14): its
 * post is a thread in the bot's room, so no list makes an automation line of
 * it. The core leaves such a run out of what it names and counts
 * (`automation_looks`, `unseen`); a line the screen reads from the records
 * itself asks this. A bot automation's run that ended with no post left
 * nothing in a bot, so it is an automation's line like any other.
 */
function runToldInBot(run: Extract<AutomationRecord, { kind: "run" }>): boolean {
  return run.thread !== undefined;
}

/**
 * Each automation's last run looked at after it came to Needs You, resting in
 * the 태스크 list's 쉬는 중: its newest finished run that is seen and that came
 * there, a once automation's by its end and another's by what its agent opened
 * (`has_results`, B15). A newer one looked at takes its place; the older ones
 * stay in the automation's records. A run that only asked and opened nothing
 * leaves no mark in its record, so it does not rest here. A run told in a bot
 * (`runToldInBot`) takes the older runs' place too, and rests nothing.
 */
export function automationRests(section: AutomationsSection | null, deviceId: string): OwnAsk[] {
  if (!section) return [];
  return section.items.flatMap((automation): OwnAsk[] => {
    const run = automation.records.find((record): record is Extract<AutomationRecord, { kind: "run" }> => record.kind === "run" && (runToldInBot(record) || (record.seen && record.ended_at_unix_ms !== undefined && (isOnce(automation) || record.has_results === true))));
    return run && !runToldInBot(run) ? [{ kind: "automation_rest", ask: { automation, run, since_unix_ms: run.ended_at_unix_ms!, device_id: deviceId } }] : [];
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
export type OwnAskPress = { kind: "mission"; ask: MissionAsk } | { kind: "automation"; ask: AutomationAsk } | { kind: "automation_look" | "automation_rest"; ask: AutomationLook } | { kind: "desk"; ask: DeskAsk } | { kind: "desk_read"; ask: DeskRead } | { kind: "connection"; ask: ConnectionAsk };

/** The id a sidebar line of `own` is numbered by (⌥n, `numbering.ts`), apart from every pane id. */
export function ownAskRowId(own: OwnAsk): string {
  return `ask:${ownAskKey(own)}`;
}

/** What pressing an item's line does, the one place its row and its ⌥n read it: a mission or an automation opens on its screen, a once automation's on the run it asks to look at, a Hide Bot thread, asking or to read, on its replies, the keyboard in the reply box, and a connection request in Settings › 외부 연결, where it is approved. */
export function pressOwnAsk(actions: Pick<import("./actions").Actions, "openMission" | "openAutomation" | "openDeskThread" | "openSettings">, own: OwnAskPress): void {
  switch (own.kind) {
    case "mission":
      return actions.openMission(own.ask.mission.id);
    case "automation":
      return actions.openAutomation(own.ask.automation.id);
    case "automation_look":
    case "automation_rest":
      return actions.openAutomation(own.ask.automation.id, own.ask.run?.number ?? own.ask.automation.look_run ?? null);
    case "desk":
    case "desk_read":
      return actions.openDeskThread(own.ask.thread, undefined, { reply: true });
    case "connection":
      return actions.openSettings("externalTools");
  }
}
