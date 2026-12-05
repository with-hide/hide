// A Hide Bot thread that asks the operator, its own 내 차례 line (PRD
// hide-bot-threads D-29, B53, B54; Doop frame ⑦; Hide Bot 2 B18), on a session
// row's three lines (mission-132 ②): its bot's face with the Needs You mark, the
// thread's first post cut to one line and how long it has waited, what it asks,
// and the bot's name where a session's project stands. A waiting card says what it
// asks leave for; a reply Hide AI read as a question says that question.
// The core names the threads (`agent_scope.desk_asks`) and holds the words
// (`desk_threads.asks`, and `desk_threads.resting` for the lines read); a
// press opens the thread's replies tab from any screen.

import { useMemo } from "react";
import type { Actions } from "../actions";
import { deviceScope } from "../agentScope";
import { BotFace, HideBotFace } from "./bot-mark";
import type { DeskBot } from "../snapshot";
import { useInterfaceTranslation } from "../i18n/client";
import { cn } from "../lib/utils";
import { askBotLine, deskAskLine, deskAsks, frontDeskAsks, pressOwnAsk, type DeskAsk } from "../ownAsks";
import type { Digit } from "../shortcuts";
import { Keycap } from "./ui/keycap";
import { useShellStore } from "../store";
import { Elapsed } from "./elapsed";
import { FoldLane } from "./sidebar-agent-row";
import { EntryContextMenu } from "./entry-menu";
import { RowTimeSlot } from "./row-time-slot";
import { threadRowMenu, useThreadRowMenu, type ThreadRowAction } from "./desk/thread-row-menu";
import { threadRow } from "../deskThreads";
import { RowPlace, SessionRowBody } from "./session-row";
import { StatusMark } from "./status-mark";
import { Button } from "./ui/button";
import { Hint } from "./ui/tooltip";

/** The Hide Bot asks the front device's tile counts (`frontDeskAsks`). */
export function useFrontDeskAsks(frontId: string): DeskAsk[] {
  const rest = useShellStore((s) => s.rest);
  const section = useShellStore((s) => s.deskThreads);
  return useMemo(() => frontDeskAsks(rest, section, frontId), [rest, section, frontId]);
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
export function useAskBot(ask: DeskAsk): { bot: DeskBot | null; line: string } {
  const { t } = useInterfaceTranslation();
  const bot = useShellStore((s) => (ask.bot === undefined ? null : s.desk?.bots?.find((one) => one.id === ask.bot) ?? null));
  return { bot, line: askBotLine(ask, bot, t) };
}

/** The face an ask's line wears: its bot's, else Hide's. */
export function AskFace({ bot }: { bot: DeskBot | null }) {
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
  // A thread is a session whose parent is the bot: its row is a session's, its question on line two and its bot's name where a project stands.
  const question = deskAskLine(ask, t);
  const lineItem = (
    <li data-motion-key={motionKey} data-desk-ask={ask.thread} data-desk-ask-kind={ask.ask.kind} data-desk-ask-rest={rest ? "true" : undefined} className={cn("group/row group/task relative flex items-start gap-xs rounded-sm pr-xs text-body hover:bg-accent", className)} style={{ paddingLeft: inset }}>
      <Hint label={name} reveals>
        <Button
          variant="text"
          size="inline"
          aria-label={name}
          data-desk-ask-open={ask.thread}
          {...data}
          className="absolute inset-0 rounded-sm focus-visible:ring-inset"
          onClick={() => pressOwnAsk(actions, { kind: "desk", ask })}
        />
      </Hint>
      <SessionRowBody
        markClassName="pointer-events-none"
        mark={<>
          <StatusMark mark="turn" read={rest} />
          <AskFace bot={bot} />
        </>}
        head={<>
          <span aria-hidden="true" className={cn("pointer-events-none min-w-0 flex-1 truncate text-foreground", task && "text-caption font-medium")}>{ask.title}</span>
          {task && row ? (
            <RowTimeSlot since={ask.since_unix_ms} label={label} title={ask.title} items={items} onSelect={select}
              elapsed={{ "data-desk-ask-elapsed": "true" }} menu={{ "data-desk-ask-menu": String(ask.thread) }} more={{ "data-desk-ask-more": String(ask.thread) }} />
          ) : (
            <Elapsed since={ask.since_unix_ms} aria-hidden="true" className="pointer-events-none shrink-0 font-mono text-caption text-muted-foreground" data-desk-ask-elapsed="true" />
          )}
          {/* The projects tree ends every row in the fold slot; a 태스크 row ends in its time. */}
          {task ? null : <FoldLane />}
        </>}
        detail={<span aria-hidden="true" className={cn("pointer-events-none min-w-0 truncate", rest ? "text-subtle-foreground" : "text-warning")} data-desk-ask-line="true">{question}</span>}
        foot={<RowPlace data-desk-ask-bot={bot?.id ?? "hide"}>{bot ? bot.name : t("desk.name")}</RowPlace>}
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
