// A Hide Bot thread that asks the operator, its own 내 차례 line (PRD
// hide-bot-threads D-29, B53, B54; Doop frame ⑦; Hide Bot 2 B18), on a session
// row's three lines (mission-132 ②): its bot's face with the Needs You mark, the
// thread's first post cut to one line and how long it has waited, what it asks,
// and the bot's name where a session's project stands. A waiting card says what it
// asks leave for; a reply Hide AI read as a question says that question. A thread
// that started a mission wears its chip after the title, on this line and its own
// row alike (mission-147), the mission's sessions having no row of their own.
// The core names the threads (`agent_scope.desk_asks`) and holds the words
// (`desk_threads.asks`, and `desk_threads.resting` for the lines read); a
// press opens the thread's replies tab from any screen. A thread whose finished
// reply no window has read is its line to read, and a thread at work its row in
// the 태스크 list's 작업 중 (`SidebarDeskThreadRow`, mission-132 bot-reads,
// operator decision 2026-12-11), drawn as a session's finished turn or a
// session at work is.

import { useMemo } from "react";
import { askBot } from "../botTalk";
import type { Actions } from "../actions";
import { QUIET_LINE_TONE } from "../agentRow";
import { deviceScope } from "../agentScope";
import { deviceBotFace } from "../deviceBots";
import { AskPlace } from "./desk/bot-talk";
import { BotFace, HideBotFace, type DeskBotFaceOf } from "./bot-mark";
import { useInterfaceTranslation } from "../i18n/client";
import { cn } from "../lib/utils";
import { askBotLine, deskAskLine, deskAsks, frontDeskAsks, frontDeskReads, pressOwnAsk, type DeskAsk, type DeskThreadLine } from "../ownAsks";
import type { Digit } from "../shortcuts";
import { Keycap } from "./ui/keycap";
import { useShellStore } from "../store";
import { Elapsed } from "./elapsed";
import { FoldLane } from "./sidebar-agent-row";
import { EntryContextMenu } from "./entry-menu";
import { RowTimeSlot } from "./row-time-slot";
import { threadRowMenu, useThreadRowMenu, type ThreadRowAction } from "./desk/thread-row-menu";
import { previewText, threadRow, threadRowName, threadToLook, threadWorkWords } from "../deskThreads";
import type { DeskBot, DeskOutput, DeskThreadMade, LookAt } from "../snapshot";
import { LookChip } from "./linked-view";
import { ThreadMissionChips } from "./mission-chip";
import { SessionRowBody } from "./session-row";
import { StatusMark } from "./status-mark";
import { ThreadMark } from "./desk/thread-mark";
import { Button } from "./ui/button";
import { ThreadPostHint } from "./desk/thread-post-hint";
import { threadPost } from "../threadTabs";

/** The Hide Bot asks the front device's tile counts (`frontDeskAsks`). */
export function useFrontDeskAsks(frontId: string): DeskAsk[] {
  const rest = useShellStore((s) => s.rest);
  const section = useShellStore((s) => s.deskThreads);
  return useMemo(() => frontDeskAsks(rest, section, frontId), [rest, section, frontId]);
}

/** The Hide Bot threads to read the front device's tile counts (`frontDeskReads`, mission-132 bot-reads). */
export function useFrontDeskReads(frontId: string): DeskThreadLine[] {
  const rest = useShellStore((s) => s.rest);
  const section = useShellStore((s) => s.deskThreads);
  return useMemo(() => frontDeskReads(rest, section, frontId), [rest, section, frontId]);
}

/** One device's Hide Bot asks, as a map of that device lists them beside its automations. */
export function useDeskAsks(deviceId: string | null | undefined): DeskAsk[] {
  const ids = useShellStore((s) => (deviceId ? deviceScope(s.rest, deviceId)?.desk_asks : undefined));
  const section = useShellStore((s) => s.deskThreads);
  return useMemo(() => (deviceId && ids ? deskAsks(section, ids, deviceId) : []), [section, ids, deviceId]);
}

/**
 * The bot whose thread asks and the ask's line under its name (PRD Hide Bot 2 B18): `배포 점검 · 서명 키를 새로
 * 만들까요?`; on a core before many bots, Hide Bot's line as it was, with no bot.
 */
export function useAskBot(ask: DeskAsk): { bot: DeskBotFaceOf | null; line: string } {
  const { t } = useInterfaceTranslation();
  // A guest's or a leading bot's question wears that bot's face (PRD bot-to-bot-talk 5).
  const who = askBot(ask);
  const bot = useShellStore((s) => (who === undefined ? null : s.desk?.bots?.find((one) => one.id === who) ?? null));
  // A bot of another device comes with the line, which stands for it while its device is away (PRD bot-other-device).
  const face = useMemo(() => (ask.device_bot ? deviceBotFace(ask.device_bot) : bot), [ask.device_bot, bot]);
  return { bot: face, line: askBotLine(ask, face, t) };
}

/** The face an ask's line wears: its bot's, else Hide's. */
export function AskFace({ bot }: { bot: DeskBotFaceOf | null }) {
  return bot ? <BotFace bot={bot} size="mark" /> : <HideBotFace className="size-(--size-agent-badge-compact)" />;
}

/**
 * The line, drawn as a session's 내 차례 row is and with its moves (operator 2026-12-04, one interface for every
 * 내 차례 line): the same row body, a press that goes where it asks (its thread's replies, keyboard in the reply box),
 * and a right-click that opens the thread's one menu (`threadRowMenu`), whose `읽음으로 표시` is its 무시하기 and
 * `안 읽음으로 표시` its undo. In the 태스크 list (`task`) it takes a 태스크 row's type, and the time gives way to `⋯` under the
 * pointer, as a session row's does (`RowTimeSlot`); a line read (`rest`) stands in 쉬는 중 with its turn mark dimmed and its line in a
 * resting row's grey. `motionKey` names the row for a list that slides its rows (`ListMotion`).
 */
export function SidebarDeskAskRow({ ask, inset, actions, className, motionKey, rest = false, task = false, number = null, ...data }: { ask: DeskAsk; inset: string; actions: Actions; className?: string; motionKey?: string; rest?: boolean; task?: boolean; /** The digit an ⌥ hold shows on it (`numbering.ts`). */ number?: Digit | null } & Record<`data-${string}`, string>) {
  const { t } = useInterfaceTranslation();
  const { bot, line } = useAskBot(ask);
  const full = useShellStore((s) => threadRow(ask.thread, s.deskThreads));
  const row = full ?? (ask.menu && { number: ask.thread, title: ask.title, bot: ask.bot, state: "asking" as const, mark_read: rest, ...ask.menu });
  const menu = useThreadRowMenu(actions);
  const name = [ask.title, bot ? null : t("desk.name"), line].filter(Boolean).join(", ");
  const label = t("deskBots.row.menu");
  const items = () => (row ? threadRowMenu(row, t) : []);
  const select = (action: ThreadRowAction) => (row ? menu.select(row, action) : undefined);
  // A thread is a session whose parent is the bot: its row is a session's, its question on line two and no third line,
  // since the bot's face says which bot (operator 2026-12-06), but for a bot of another device.
  const question = deskAskLine(ask, t);
  const lineItem = (
    <li data-motion-key={motionKey} data-desk-ask={ask.thread} data-desk-ask-kind={ask.ask.kind} data-desk-ask-rest={rest ? "true" : undefined} className={cn("group/row group/task relative flex items-start gap-xs rounded-sm pr-xs text-body hover:bg-accent", className)} style={{ paddingLeft: inset }}>
      <ThreadPostHint post={threadPost(full)} label={name} reveals>
        <Button
          variant="text"
          size="inline"
          aria-label={name}
          data-desk-ask-open={ask.thread}
          {...data}
          className="absolute inset-0 rounded-sm focus-visible:ring-inset"
          onClick={() => pressOwnAsk(actions, { kind: "desk", ask })}
        />
      </ThreadPostHint>
      <SessionRowBody
        markClassName="pointer-events-none"
        mark={<>
          <StatusMark mark="turn" read={rest} />
          <AskFace bot={bot} />
        </>}
        head={<>
          <span aria-hidden="true" className={cn("pointer-events-none min-w-0 flex-1 truncate text-foreground", task && "text-caption font-medium")}>{ask.title}</span>
          <ThreadMissionChips ids={full?.row_missions} onOpen={(id) => actions.openMission(id)} />
          {task && row ? (
            <RowTimeSlot since={ask.since_unix_ms} label={label} title={ask.title} items={items} onSelect={select}
              elapsed={{ "data-desk-ask-elapsed": "true" }} menu={{ "data-desk-ask-menu": String(ask.thread) }} more={{ "data-desk-ask-more": String(ask.thread) }} />
          ) : (
            <Elapsed since={ask.since_unix_ms} aria-hidden="true" className="pointer-events-none shrink-0 font-mono text-caption text-muted-foreground" data-desk-ask-elapsed="true" />
          )}
          {/* The projects tree ends every row in the fold slot; a 태스크 row ends in its time. */}
          {task ? null : <FoldLane />}
        </>}
        detail={<span aria-hidden="true" className={cn("pointer-events-none min-w-0 truncate", rest ? QUIET_LINE_TONE : "text-warning")} data-desk-ask-line="true">{question}</span>}
        foot={ask.device_bot ? <AskPlace bot={ask.device_bot} /> : undefined}
      />
      {number !== null ? <Keycap number={number} /> : null}
    </li>
  );
  return (
    <>
      {row ? <EntryContextMenu asChild label={label} title={ask.title} items={items} onSelect={select} data-desk-ask-context={String(ask.thread)}>{lineItem}</EntryContextMenu> : lineItem}
      {menu.dialog}
    </>
  );
}

/** The bot a thread's row names: its own, or on a core before many bots none, which reads as Hide's. */
function useRowBot(bot: string | undefined): DeskBot | null {
  return useShellStore((s) => (bot === undefined ? null : s.desk?.bots?.find((one) => one.id === bot) ?? null));
}

/**
 * The View thread's sessions or its bot opened that the operator has not looked at, as a session row's 볼 것 chip takes it:
 * the newest of what the core says the thread made (`threadToLook`), how many there are, and the project it opens in.
 */
function useThreadLook(made: DeskThreadMade | undefined): { look: LookAt; output: DeskOutput; project: string | null } | null {
  return useMemo(() => {
    const found = threadToLook(made);
    if (!found) return null;
    const { output, project, count } = found;
    return { output, project, look: { group: "done", count, view_id: output.id, label: output.label, workspace_id: project, checkout_id: output.checkout } };
  }, [made]);
}

/**
 * A Hide Bot thread's own row, a session whose parent is its bot, in the group the core stands it in (`line.group`): its
 * finished reply no window has read (mission-132 bot-reads), drawn as a session's finished turn is, or at work (`work`),
 * drawn as a session at work is, for itself and every session it started, which have no row of their own (operator
 * decision 2026-12-11). Both on the same row body: the thread's own mark (`ThreadMark`, as its room's reply bar draws it:
 * green for a finished reply, the white dot for a stopped or cut one, the grey dot breathing while its agent thinks and
 * held still while only its sessions work) beside its bot's face, `#N` and its first post with the time its reply came or
 * it last moved, the reply's one line (Hide AI's summary of it, else its first line) while it is to read, none at work,
 * whose hover says what it does now (`threadWorkWords`), and the 볼 것 chip of a View it opened that the operator has not
 * looked at, which opens that View at once on the thread's desk; no line names the bot, whose face says it (operator
 * 2026-12-06). It stands for every mission it started too, whose sessions have no row of their own (operator decision
 * 2026-12-11, mission-147): one chip each after the title (`row_missions`, the sidebar Conductor row's chip), open or closed
 * and not read, a press on which opens the mission's map. A press on the row opens its replies in its bot's room, never a
 * session's pane, which reads a reply and takes a line to read away; a right-click opens the thread's one menu, whose
 * `읽음으로 표시` is its 무시하기.
 */
export function SidebarDeskThreadRow({ line, work = false, inset, actions, className, motionKey, task = false, number = null, ...data }: { line: DeskThreadLine; /** It stands in 작업 중. */ work?: boolean; inset: string; actions: Actions; className?: string; motionKey?: string; task?: boolean; /** The digit an ⌥ hold shows on it (`numbering.ts`). */ number?: Digit | null } & Record<`data-${string}`, string>) {
  const { t } = useInterfaceTranslation();
  const { row } = line;
  const bot = useRowBot(row.bot);
  const jobs = useShellStore((s) => s.deskJobs?.jobs);
  const byId = useMemo(() => Object.fromEntries((jobs ?? []).map((job) => [job.id, job])), [jobs]);
  const reply = work ? null : previewText(row, byId, t)?.text ?? null;
  const doing = work ? threadWorkWords(row, t) : null;
  const look = useThreadLook(row.made);
  const menu = useThreadRowMenu(actions);
  const title = threadRowName(row);
  const place = bot ? bot.name : t("desk.name");
  const name = [title, place, reply ?? doing].filter(Boolean).join(", ");
  const label = t("deskBots.row.menu");
  const items = () => threadRowMenu(row, t);
  const select = (action: ThreadRowAction) => menu.select(row, action);
  // The read row's test marks, and the same under `desk-work` for a row at work.
  const of = work ? "desk-work" : "desk-read";
  const lineItem = (
    <li data-motion-key={motionKey} {...{ [`data-${of}`]: line.thread }} className={cn("group/row group/task relative flex items-start gap-xs rounded-sm pr-xs text-body hover:bg-accent", className)} style={{ paddingLeft: inset }}>
      <ThreadPostHint post={threadPost(row)} label={name} lead={doing} reveals>
        <Button
          variant="text"
          size="inline"
          aria-label={name}
          {...{ [`data-${of}-open`]: line.thread }}
          {...data}
          className="absolute inset-0 rounded-sm focus-visible:ring-inset"
          onClick={() => pressOwnAsk(actions, { kind: "desk_thread", ask: line })}
        />
      </ThreadPostHint>
      <SessionRowBody
        markClassName="pointer-events-none"
        mark={<>
          <ThreadMark row={row} />
          <AskFace bot={bot} />
        </>}
        head={<>
          <span aria-hidden="true" className={cn("pointer-events-none min-w-0 flex-1 truncate text-foreground", task && "text-caption font-medium")}>{title}</span>
          <ThreadMissionChips ids={row.row_missions} onOpen={(id) => actions.openMission(id)} />
          {task ? (
            <RowTimeSlot since={line.since_unix_ms} label={label} title={row.title} items={items} onSelect={select}
              elapsed={{ [`data-${of}-elapsed`]: "true" }} menu={{ [`data-${of}-menu`]: String(line.thread) }} more={{ [`data-${of}-more`]: String(line.thread) }} />
          ) : (
            <Elapsed since={line.since_unix_ms} aria-hidden="true" className="pointer-events-none shrink-0 font-mono text-caption text-muted-foreground" {...{ [`data-${of}-elapsed`]: "true" }} />
          )}
          {task ? null : <FoldLane />}
        </>}
        detail={reply ? <span aria-hidden="true" className="pointer-events-none min-w-0 truncate text-foreground" data-desk-read-line="true">{reply}</span> : null}
        foot={look ? <LookChip look={look.look} onOpen={() => actions.openThreadOutput(line.thread, look.output, look.project)} /> : null}
      />
      {number !== null ? <Keycap number={number} /> : null}
    </li>
  );
  return (
    <>
      <EntryContextMenu asChild label={label} title={row.title} items={items} onSelect={select} {...{ [`data-${of}-context`]: String(line.thread) }}>{lineItem}</EntryContextMenu>
      {menu.dialog}
    </>
  );
}
