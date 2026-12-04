// One message of a conversation, the one layout a Hide Bot thread and a session's conversation share (Doop page
// `가독성 (Slack처럼) 12-03`, ThreadMsg; operator 2026-12-03, "코드나 사람 관점에서 일관성"): a face column, the writer's name
// and time over the message, and a writer's messages minutes apart grouped under one head. What fills a message (words,
// gray lines, cards, letter bands) is the conversation's own parts; the caller picks the face and the name.

import type { ReactNode } from "react";
import { groupsWith } from "../../deskThreads";
import { cn } from "../../lib/utils";
import { ThreadClock } from "../desk/thread-clock";

/**
 * Who writes a row and when: `key` tells writers apart (`me`, a bot, an agent); a row with no time of its own is null.
 * `message` names the one answer the row is part of (a bot reply's turn), whose rows are one message however long it
 * took, as the rows inside it carry times out of order, and `messageAt` is that answer's own time, which answers are
 * compared by whatever their rows carry (review round 2, C2); a session's lines each carry their own time in order,
 * and neither.
 */
export type MessageWriter = { key: string; at: number | null; message?: string; messageAt?: number | null };

/**
 * Whether each row joins the message before it: a row of the same answer always (`message`, review round 1 C2: a
 * letter that came at 13:01 inside an answer written at 13:10 is that answer's), else the same writer under five
 * minutes apart (`groupsWith`), a row with no time of its own joining the writer's message it follows; a row with no
 * writer (a line between messages) ends a group. Each row's time is its own, else the one before it in its group, else the first one after it there, so a
 * message that opens with a gray line (no time) still heads with the time its words carry.
 */
export function messageGroups<R, W extends MessageWriter = MessageWriter>(rows: readonly R[], writerOf: (row: R) => W | null): { writer: W | null; grouped: boolean; ends: boolean; at: number | null }[] {
  // The row before: its writer, the time the next row is compared with (its answer's, else its own) and the time it shows.
  let last: { key: string; compared: number | null; shown: number | null; message?: string } | null = null;
  const groups = rows.map((row) => {
    const writer = writerOf(row);
    const before = last;
    const sameAnswer = writer?.message !== undefined && writer.message === before?.message;
    // An answer is compared by its own time, a card at its start or its end whatever time it came at.
    const own = writer === null ? null : writer.message !== undefined ? (writer.messageAt ?? writer.at) : writer.at;
    const grouped = writer !== null && before !== null && before.key === writer.key && (sameAnswer || own === null || before.compared === null || groupsWith(before.compared, own));
    const at = writer?.at ?? (grouped ? (before?.shown ?? null) : null);
    last = writer === null ? null : { key: writer.key, compared: own ?? (grouped ? (before?.compared ?? null) : null), shown: at, message: writer.message };
    return { writer, grouped, ends: true, at };
  });
  // A message's rows before its first time take that time, and a row the next one joins does not end its message.
  let after: number | null = null;
  for (let index = groups.length - 1; index >= 0; index -= 1) {
    const group = groups[index]!;
    group.ends = !(groups[index + 1]?.grouped ?? false);
    if (group.writer === null) {
      after = null;
      continue;
    }
    if (group.at === null) group.at = after;
    after = group.grouped ? group.at : null;
  }
  return groups;
}

/**
 * The room above a row that joins its writer's message from a post or a turn of its own (a second post of mine within
 * the group's minutes, a second letter from one session): one value in the bot's thread, its queue and a session's
 * conversation (Doop ThreadMsg, 8). The rows inside one message keep their own gaps (a turn's parts, a run's rail).
 */
export const JOINED_ROOM = "pt-sm";

/** The grid every message and every aside of a conversation stands in, so their columns line up. */
const MESSAGE_GRID = "grid min-w-0 grid-cols-[var(--size-control)_1fr] gap-x-[calc(var(--spacing-sm)+var(--spacing-xxs))] px-lg";

/**
 * A message: `face` in the face column, then `name` and `at` over `children`. `grouped`, it joins the message before it:
 * no face or head and no room of its own above, its rows' own gaps spacing it (an opened run's rail runs on unbroken),
 * its time in the face column on hover. `ends`, the next row does not join it, so the message keeps its room below:
 * a message has room above and below, and two messages stand that room twice apart (Doop ThreadMsg; operator
 * 2026-12-04, "스레드에서도 간격이 살짝 더"). `tools` stand over its top right on hover; a hovered message lights.
 */
export function ThreadMessage({ face, name, at, grouped, ends, tools = null, children, ...data }: {
  face: ReactNode;
  name: string;
  at: number | null;
  grouped: boolean;
  ends: boolean;
  tools?: ReactNode;
  children: ReactNode;
} & Record<`data-${string}`, string | undefined>) {
  return (
    <div className={cn("group/message relative hover:bg-accent", MESSAGE_GRID, !grouped && "pt-sm", ends && "pb-sm")} data-desk-message-grouped={grouped ? "true" : undefined} {...data}>
      {grouped ? (
        <span aria-hidden="true" className="flex h-[calc(var(--text-subhead)*1.625)] items-center justify-end opacity-0 group-hover/message:opacity-100">{at !== null ? <ThreadClock at={at} className="tracking-tight" /> : null}</span>
      ) : <span className="flex items-start">{face}</span>}
      <div className="flex min-w-0 flex-col">
        {grouped ? null : (
          <div className="flex min-w-0 items-baseline gap-sm" data-desk-message-head="true">
            <b className="min-w-0 truncate text-body font-semibold text-foreground">{name}</b>
            {at !== null ? <ThreadClock at={at} /> : null}
          </div>
        )}
        {children}
      </div>
      {tools}
    </div>
  );
}

/** A row that is no one's message but stands in the messages' column (a letter from another session, a background task's end): it ends a group. */
export function MessageAside({ children, ...data }: { children: ReactNode } & Record<`data-${string}`, string | undefined>) {
  return (
    <div className={cn(MESSAGE_GRID, "py-xs")} {...data}>
      <span aria-hidden="true" />
      <div className="flex min-w-0 flex-col">{children}</div>
    </div>
  );
}
