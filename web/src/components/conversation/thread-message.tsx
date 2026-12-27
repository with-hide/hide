// One message of a conversation, the one layout a Hide Bot thread and a session's conversation share (Doop page
// `가독성 (Slack처럼) 12-03`, ThreadMsg; operator 2026-12-03, "코드나 사람 관점에서 일관성"): a face column, the writer's name
// and time over the message, and a writer's messages minutes apart grouped under one head. What fills a message (words,
// gray lines, cards, letter bands) is the conversation's own parts; the caller picks the face and the name.

import { createContext, useState, type ReactNode } from "react";
import { groupsWith } from "../../deskThreads";
import { cn } from "../../lib/utils";
import { ThreadClock } from "../desk/thread-clock";

/**
 * Who writes a row and when: `key` tells writers apart (`me`, a bot, an agent); a row with no time of its own is null.
 * `message` names the one answer the row is part of (a bot reply's turn), whose rows are one message however long it
 * took, as the rows inside it carry times out of order, and `messageAt` is that answer's own time, which answers are
 * compared by whatever their rows carry (review round 2, C2); a session's lines each carry their own time in order,
 * and neither. `apart` starts a message of its own whoever wrote the one before: something stands between them (the lines
 * of the threads started from it).
 */
export type MessageWriter = { key: string; at: number | null; message?: string; messageAt?: number | null; apart?: boolean };

/**
 * Whether each row joins the message before it: a row of the same answer always (`message`, review round 1 C2: a
 * letter that came at 13:01 inside an answer written at 13:10 is that answer's), else the same writer under five
 * minutes apart (`groupsWith`), a row with no time of its own joining the writer's message it follows; a row with no
 * writer (a line between messages) ends a group. Each row's time is its own, else the one before it in its group, else the first one after it there, so a
 * message that opens with a gray line (no time) still heads with the time its words carry. `head` is the index of the
 * row that heads the message, which a message's rows light by together; `timed`, a joined row is a post of its own
 * whose minute the row above does not already show, the one joined row whose time the face column shows on hover.
 */
export function messageGroups<R, W extends MessageWriter = MessageWriter>(rows: readonly R[], writerOf: (row: R) => W | null): { writer: W | null; grouped: boolean; ends: boolean; at: number | null; head: number; timed: boolean }[] {
  // The row before: its writer, the time the next row is compared with (its answer's, else its own) and the time it shows.
  let last: { key: string; compared: number | null; shown: number | null; message?: string; head: number } | null = null;
  const groups = rows.map((row, index) => {
    const writer = writerOf(row);
    const before = last;
    const sameAnswer = writer?.message !== undefined && writer.message === before?.message;
    // An answer is compared by its own time, a card at its start or its end whatever time it came at.
    const own = writer === null ? null : writer.message !== undefined ? (writer.messageAt ?? writer.at) : writer.at;
    const grouped = writer !== null && before !== null && !writer.apart && before.key === writer.key && (sameAnswer || own === null || before.compared === null || groupsWith(before.compared, own));
    const at = writer?.at ?? (grouped ? (before?.shown ?? null) : null);
    const head = grouped ? before!.head : index;
    const timed = grouped && !sameAnswer && writer.at !== null && (before!.shown === null || minute(writer.at) !== minute(before!.shown));
    last = writer === null ? null : { key: writer.key, compared: own ?? (grouped ? (before?.compared ?? null) : null), shown: at, message: writer.message, head };
    return { writer, grouped, ends: true, at, head, timed };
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

/**
 * A message's own column that shrinks to what it holds (the operator's words and files, an approval's command): each
 * part is held to the column's width, so a part kept to one line (a quote's head, a file's name) is cut there rather
 * than widening the message past its conversation, which would then scroll sideways (operator report 2026-12-18).
 */
export const MESSAGE_COLUMN = "flex min-w-0 flex-col items-start *:max-w-full";

function minute(at: number): number {
  return Math.floor(at / 60_000);
}

/**
 * Which message the pointer is over, by its head row (`messageGroups`' `head`): a message of many rows, each a row of
 * the list, lights as one wherever the pointer is in it (operator 2026-12-04: a letter's band and the words under it
 * read as one message).
 */
export function useMessageHover(): { lit: (head: number) => boolean; hover: (head: number, on: boolean) => void } {
  const [over, setOver] = useState<number | null>(null);
  return { lit: (head) => over === head, hover: (head, on) => setOver((now) => (on ? head : now === head ? null : now)) };
}

/** The grid every message and every aside of a conversation stands in, so their columns line up. */
const MESSAGE_GRID = "grid min-w-0 grid-cols-[var(--size-control)_1fr] gap-x-[calc(var(--spacing-sm)+var(--spacing-xxs))] px-lg";

/**
 * The phone's form of a message and an aside (operator 2026-12-07, option B of the phone thread's margin): no face column, so
 * the words start at the screen's own inset, and a list steps in by about 18 px (`--md-list-step`) rather than 1.5em.
 */
const PHONE_MESSAGE = "flex min-w-0 flex-col px-lg [--md-list-step:calc(var(--spacing-lg)+var(--spacing-xxs))]";

/**
 * The phone's head row (operator 2026-12-07, sizes 2026-12-11): the desktop's face a step larger (`--size-control-lg` in
 * place of the `--size-control` every face is drawn at) beside the name in the phone's own size (`--text-mobile-message-name`),
 * centred on one line.
 */
const PHONE_FACE = "flex shrink-0 [--size-control:var(--size-control-lg)]";

/**
 * The side of the message the lines of the threads started from it stand on (`ThreadLines`): the left of the words, and the
 * right under the operator's bubble, with no title or branch (Doop frame 23 section 3, A), which `ThreadMessage` `mine` provides.
 */
export const MessageSide = createContext<"left" | "right">("left");

/**
 * The operator's own message in a bot's conversation and its thread, and in every conversation on the phone (Doop 16, `MineBubble`): no face, name or
 * time, its words a bubble at the right (`DeskUserMessage`), held to 72% of the conversation's width (`MINE_WIDTH`) so it
 * never reaches the left edge where the bot's messages stand, and the lines of the threads started from it hanging under it
 * at the right, as wide as they need.
 */
const MINE = "flex min-w-0 flex-col items-end px-lg";

/** How wide the operator's words and files may grow in `MINE`; the lines under them take what they need. */
export const MINE_WIDTH = "max-w-[72%]";

/** The operator's bubble (Doop 16, `MineBubble`): the card's fill, the round corners, the words' own size. */
export const MINE_BUBBLE = "rounded-xl bg-card px-[calc(var(--spacing-md)+var(--spacing-xxs))] py-[calc(var(--spacing-sm)+var(--size-hairline))]";

/**
 * A message: `face` in the face column, then `name` and `at` over `children`; `mine`, the operator's own, a bubble at the
 * right with neither (`MINE`). `grouped`, it joins the message before it:
 * no face or head, `room` above it inside the message (the joined room, a turn's part gap, none along a run's rail), so
 * the message lights unbroken, and its time in the face column on hover only when `timed`. `lit`, the pointer is
 * somewhere in its message (`useMessageHover`), which `onHover` tells. `ends`, the next row does not join it, so the message keeps its room below:
 * a message has room above and below, and two messages stand that room twice apart (Doop ThreadMsg; operator
 * 2026-12-04, "스레드에서도 간격이 살짝 더"). `tools` stand over its top right on hover; a hovered message lights, at half a
 * row's hover (`--message-hover`), since it lights many lines at once.
 */
export function ThreadMessage({ face, name, at, grouped, ends, room = "", timed = false, lit = false, onHover, tools = null, size, mine = false, children, ...data }: {
  face: ReactNode;
  /** The writer's name, or the chip that goes to it (another session's). */
  name: ReactNode;
  at: number | null;
  grouped: boolean;
  ends: boolean;
  room?: string;
  timed?: boolean;
  lit?: boolean;
  onHover?: (on: boolean) => void;
  tools?: ReactNode;
  /**
   * `phone`: the face beside the name on the head row, both a step larger, and no face column, the words from the screen's inset
   * (`PHONE_MESSAGE`). `window`: the small ask window's, the bot's small face beside its words; a message given no `face` is the operator's, at the right.
   */
  size?: "phone" | "window";
  /**
   * The operator's own message, outside the small ask window, which draws its own at the right: a bubble with no face or time,
   * and no name unless `name` says where it came from (`나 · Muse에서`), a caption over it.
   */
  mine?: boolean;
  children: ReactNode;
} & Record<`data-${string}`, string | undefined>) {
  if (size === "window") {
    // The small ask window's (Doop `Hide & Peek 최종 UI`, 02): the operator's message a bubble at the right with no head
    // (`DeskUserMessage`), an answer the bot's small face beside its words with no name or time, the face's column kept
    // empty by the answer's later parts so their words line up.
    if (face === null) return <div className="flex min-w-0 flex-col items-end gap-[calc(var(--spacing-xs)+var(--spacing-xxs))]" data-desk-message-grouped={grouped ? "true" : undefined} {...data}>{children}</div>;
    return (
      <div className="flex min-w-0 gap-sm" data-desk-message-grouped={grouped ? "true" : undefined} {...data}>
        <span className="flex w-(--size-icon-lg) shrink-0 items-start pt-xxs" data-message-face="column">{grouped ? null : face}</span>
        <div className="flex min-w-0 flex-1 flex-col gap-[calc(var(--spacing-xs)+var(--spacing-xxs))]">{children}</div>
      </div>
    );
  }
  if (mine) {
    // Its hover tools stand in its own room above the bubble, the tools' height, so they never cover what the message
    // before it ends with, such as the right end of the lines under my last bubble (operator, mission-168 fix-2 A); with
    // no tools (the phone) the room is a message's.
    return (
      <div className={cn("group/message relative", MINE, tools ? "pt-(--size-control)" : grouped ? room : "pt-sm", ends && "pb-sm")} onPointerEnter={onHover ? () => onHover(true) : undefined} onPointerLeave={onHover ? () => onHover(false) : undefined} data-desk-message-grouped={grouped ? "true" : undefined} data-desk-message-mine="true" {...data}>
        {grouped || name === null ? null : <span className="max-w-full truncate pb-xxs text-caption text-muted-foreground" data-desk-message-head="true">{name}</span>}
        <MessageSide.Provider value="right">{children}</MessageSide.Provider>
        {tools}
      </div>
    );
  }
  const phone = size === "phone";
  const head = grouped ? null : (
    <div className={cn("flex min-w-0 gap-sm", phone ? "items-center" : "items-baseline")} data-desk-message-head="true">
      {phone ? <span className={PHONE_FACE} data-message-face="head">{face}</span> : null}
      <b className={cn("min-w-0 truncate font-semibold text-foreground", phone ? "text-mobile-message-name" : "text-body")}>{name}</b>
      {at !== null ? <ThreadClock at={at} /> : null}
    </div>
  );
  return (
    <div
      className={cn("group/message relative data-[lit=true]:bg-message-hover", phone ? PHONE_MESSAGE : MESSAGE_GRID, grouped ? room : "pt-sm", ends && "pb-sm")}
      data-lit={lit ? "true" : undefined}
      onPointerEnter={onHover ? () => onHover(true) : undefined}
      onPointerLeave={onHover ? () => onHover(false) : undefined}
      data-desk-message-grouped={grouped ? "true" : undefined}
      {...data}
    >
      {phone ? (
        <>
          {head}
          {children}
        </>
      ) : (
        <>
          {grouped ? (
            <span aria-hidden="true" className="flex h-[calc(var(--text-subhead)*1.625)] items-center justify-end opacity-0 group-hover/message:opacity-100">{timed && at !== null ? <ThreadClock at={at} className="tracking-tight" /> : null}</span>
          ) : <span className="flex items-start" data-message-face="column">{face}</span>}
          <div className="flex min-w-0 flex-col">
            {head}
            {children}
          </div>
        </>
      )}
      {tools}
    </div>
  );
}

/**
 * A row that is no one's message but stands in the messages' column (a letter from another session, a background task's end): it
 * ends a group. `phone`: at the phone's message inset, with no face column to stand beside.
 */
export function MessageAside({ size, children, ...data }: { size?: "phone"; children: ReactNode } & Record<`data-${string}`, string | undefined>) {
  if (size === "phone") return <div className={cn(PHONE_MESSAGE, "py-xs")} {...data}>{children}</div>;
  return (
    <div className={cn(MESSAGE_GRID, "py-xs")} {...data}>
      <span aria-hidden="true" />
      <div className="flex min-w-0 flex-col">{children}</div>
    </div>
  );
}
