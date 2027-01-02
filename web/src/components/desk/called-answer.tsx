// A bot called with `@` in a room as the conversation draws it (ADR 0071, Called from the room; Doop `부른 봇의 답`, 1 to
// 3): its message before its first answer, and the operator's words an answer heads itself with once something stands
// between the two. Its answers are `DeskChat`'s own rows and its thread's line is `ThreadLines`', here as everywhere.

import type { ReactNode } from "react";
import { useInterfaceTranslation } from "../../i18n/client";
import { otherBots, seatBot } from "../../botTalk";
import { askBefore, calledThread, type RoomThreads } from "../../calledAnswers";
import type { DeskDeviceBot, DeskItem, DeskJob, DeskThreadRow } from "../../snapshot";
import type { StartedThreads } from "../../talkLines";
import { ThreadMessage } from "../conversation/thread-message";
import type { RailSize } from "../conversation/rail";
import { StatusMark } from "../status-mark";
import { TalkFace, useTalkBots, useTalkNames } from "./bot-talk";
import { ThreadSays } from "./thread-lines";

/** The called bot of `row` in the place its answer will stand: what its thread says it does, over `line`, the thread's one line. */
export function CalledMessage({ row, jobs, size, line }: { row: DeskThreadRow; jobs: Readonly<Record<string, DeskJob>>; size: RailSize; line: ReactNode }) {
  const bot = seatBot(row);
  const name = useTalkNames(row)(bot);
  const device = useTalkBots(row).find((one) => one.id === bot)?.device;
  return (
    <ThreadMessage
      face={<TalkFace bot={bot} row={row} size="message" agent={row.agent} />}
      name={device ? <>{name} <span className="text-caption font-normal text-muted-foreground">{device}</span></> : name}
      at={row.at_unix_ms} grouped={false} ends size={size === "phone" ? "phone" : undefined} data-desk-called={String(row.number)}
    >
      <ThreadSays row={row} jobs={jobs} mark={<StatusMark mark="going" />} />
      {line}
    </ThreadMessage>
  );
}

/** `나 · <words>`, one line over an answer that does not stand right after what it answers. */
export function AskQuote({ words }: { words: string }) {
  const { t } = useInterfaceTranslation();
  return <p className="mt-xxs mb-xs min-w-0 truncate border-l-2 border-border pl-sm text-caption text-muted-foreground" data-desk-called-ask="true">{t("desk.list.me")} · {words}</p>;
}

/**
 * What a room draws around the bots called in it, for its `MessageLines`, on the desktop and the phone: `over` an answer the
 * words it answers, `after` the operator's message each bot that has not answered yet, and `under` an answer its thread's
 * line. `line` draws one thread's line as the room draws them all.
 */
export function calledLines({ threads, items, head, jobs, names, size, line }: { threads: RoomThreads; items: readonly DeskItem[]; head: number | null; jobs: Readonly<Record<string, DeskJob>>; names: (row: DeskThreadRow, bot: string) => string; size: RailSize; line: (row: DeskThreadRow) => ReactNode }) {
  const rowOf = (item: number): DeskThreadRow | null => {
    const thread = calledThread(items.find((one) => one.id === item));
    return thread === null ? null : ([...threads.answered.values()].find((row) => row.number === thread) ?? null);
  };
  return {
    over: (item: number): ReactNode => {
      const row = rowOf(item);
      const words = row && askBefore(items, item, row, head, [seatBot(row), ...otherBots(row).map((one) => one.bot)].map((bot) => names(row, bot)));
      return words ? <AskQuote words={words} /> : null;
    },
    under: (item: number): ReactNode => {
      const row = threads.answered.get(item);
      return row ? line(row) : null;
    },
    after: (item: number): ReactNode => {
      const rows = threads.waiting.get(item);
      return rows ? rows.map((row) => <CalledMessage key={row.number} row={row} jobs={jobs} size={size} line={line(row)} />) : null;
    },
  };
}

/** The bots of other devices the called threads among `started` name, whose faces their answers wear. */
export function calledDeviceBots(started: StartedThreads): readonly DeskDeviceBot[] {
  const bots = [...started.values()].flat().flatMap((row) => (row.in_room ? (row.device_bots ?? []) : []));
  return [...new Map(bots.map((bot) => [bot.id, bot])).values()];
}

/** A called bot's answer pressed for its thread, where talk with that bot goes on (`답하기`, `스레드 열기`): the thread and the reply the answer is of; null for any other message, and once its thread is gone. */
export function calledPost(threads: RoomThreads, items: readonly DeskItem[], item: number): { thread: number; reply: number | null } | null {
  const thread = calledThread(items.find((one) => one.id === item));
  const row = thread === null ? undefined : [...threads.answered.values()].find((one) => one.number === thread);
  return row ? { thread: row.number, reply: row.in_room?.answers?.find((one) => one.item === item)?.reply ?? null } : null;
}
