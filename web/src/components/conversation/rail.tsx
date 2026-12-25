// A message's activity as a timeline (Doop page `Activity lines 12-04`, option B; operator 2026-12-04, "B가 훨
// 나은듯?"; frame dqk_SRhC8M, operator 2026-12-18): inside an agent's or a bot's message, each step it took is one
// short line on a thin rail at the words' left edge, its mark telling its kind: a small dot for a step (words before
// a later call as its title, a run of calls, a mission, where background work ended), the working blue dot for the
// running turn's newest step, ＋ for a new session (option D, operator 2026-12-04), an envelope for a letter, a green
// check for a session that finished, a red square for one whose program ended, and a turn cut short a plain dot.
// A turn's steps share one rail from two steps on; closing words, a turn's one step, a finished turn's one line, the
// working line, questions, Views and cards stand off it and break it.
// The desktop draws its conversations
// so (a bot's thread, a session beside Desk, a pane's conversation), and the phone draws a session's conversation with
// the same parts at its own reading size (`size="phone"`, mission-131 phone-rail).

import { CheckIcon, ChevronDownIcon, ChevronRightIcon, ChevronUpIcon, MailIcon, PlusIcon } from "lucide-react";
import { Fragment, type ComponentPropsWithRef, type ReactNode } from "react";
import { useInterfaceTranslation } from "../../i18n/translator";
import { cn } from "../../lib/utils";
import { ClockWords } from "../desk/thread-clock";
import { RowOverlayButton } from "../ui/row-button";
import type { ConversationRow, Letter } from "./rows";
import { endState, useEndWords, type EndState } from "./session-end-line";
import type { SessionEnd } from "../../desk";
import { letterPeerName } from "../letter-mark";

/**
 * A step's mark: `step` a small dot, `now` the running turn's newest step's, in the working blue, `letter` an envelope, `done` a check, `stopped` a square, `new` a new session's ＋
 * on a small tile, `none` no mark, the rail running past (a call of an opened run, under the run's line).
 */
export type RailMark = "step" | "now" | "letter" | "done" | "stopped" | "new" | "none";

/**
 * Whether the rail runs up to the step before and down to the step after; `afterApart` when the step before it on the
 * rail stands apart (a letter), whose own room below then already parts them.
 */
export type RailLink = { above: boolean; below: boolean; afterApart?: boolean };

/** The word a letter's kind is said in, wherever the letter is drawn (요청, 답장, 보고, 진행, 막힘, 감시; 편지 for one with no kind). */
export const LETTER_KIND_WORD = {
  request: "conversation.letter.kind.request",
  reply: "conversation.letter.kind.reply",
  report: "conversation.letter.kind.report",
  progress: "conversation.letter.kind.progress",
  block: "conversation.letter.kind.block",
  watch: "conversation.letter.kind.watch",
} as const;

export const RAIL_ALONE: RailLink = { above: false, below: false };

/**
 * The rail's reading size: the desktop's caption, or the phone's body text, one step larger for a phone held at reading
 * distance (operator 2026-12-05). The marks, the rail and the room between steps stay the same; a step's mark stays
 * centred on its first line, which the room is measured from (`ROOM`).
 */
export type RailSize = "desktop" | "phone";

const RAIL_TEXT: Record<RailSize, string> = { desktop: "text-caption", phone: "text-body" };

/**
 * Which steps a rail joins (option B): a step joins the one before it when both stand on the rail and it stands in the
 * same message (`joins`, the message's own rule, `messageGroups`' `grouped`, or a row inside one answer); anything off
 * the rail between them breaks it. A unit off the rail is linked to nothing. `apart` marks a step that stands apart (a
 * letter, `standsApart`), so the step joined after it knows the room between them is already kept.
 */
export function railLinks(units: readonly { rail: boolean; joins: boolean; apart?: boolean }[]): RailLink[] {
  return units.map((unit, index) => {
    if (!unit.rail) return RAIL_ALONE;
    const before = units[index - 1];
    const after = units[index + 1];
    const above = unit.joins && before?.rail === true;
    return { above, below: after !== undefined && after.rail && after.joins, afterApart: above && before.apart === true };
  });
}

/** Whether a conversation row stands apart from its neighbours on the rail: a letter (operator 2026-12-05). */
export function standsApart(row: ConversationRow): boolean {
  return row.kind === "letter";
}

/**
 * Whether a conversation row stands on the rail (Doop frame dqk_SRhC8M ②, operator 2026-12-18): a run of calls, a new
 * session or a mission, a letter, a session's end, progress words (a step's title) and where background work ended. The
 * operator's words, the agent's reply, a finished turn's one line, a turn's one step (`bare`: a rail starts at two), the
 * working line under the steps, a question, a plan, the outputs and Views it opened and where the agent compacted
 * stand off it.
 */
export function onRail(row: ConversationRow): boolean {
  switch (row.kind) {
    case "part":
      // A new session and a mission are steps; a plan's steps and an opened output stand off the rail, as words do.
      return row.line.part.kind === "spawn" || row.line.part.kind === "mission";
    case "run":
      return !row.bare;
    case "progress":
      return !row.bare;
    case "letter":
    case "end":
    case "background":
      return true;
    case "foot":
      return false;
    case "trail":
    case "user":
    case "notices":
    case "text":
    case "views":
    case "question":
    case "new_words":
    case "compaction":
    case "turn_end":
      return false;
  }
}

const plainWords = (text: string): ReactNode => text;

/**
 * A run's line where the rail puts it (frame dqk_SRhC8M ②): off the rail as a turn's one line (`bare`), hung with no
 * mark of its own under the words right before it (`under`), else a step of its own, the running turn's newest on the
 * working blue dot (`now`). `children` is the run's line and its list (`RunTrail`).
 */
export function RailRun({ row, link, size, children }: { row: Extract<ConversationRow, { kind: "run" }>; link: RailLink; size?: RailSize; children: ReactNode }) {
  if (row.bare) return children;
  return <RailItem mark={row.under ? "none" : row.now ? "now" : "step"} link={link} size={size} data-rail-run={row.under ? "under" : "step"}>{children}</RailItem>;
}

/**
 * Words before a later call as a step's title (frame dqk_SRhC8M ②): in the subtle grey, the running turn's newest step
 * (`now`) in the text colour on the working blue dot, the calls after them hung under them. Their Markdown takes the
 * title's colour, never the editor's own text colour.
 */
export function RailProgress({ link, size, now = false, bare = false, children, ...rest }: { link: RailLink; size?: RailSize; now?: boolean; /** The turn's one step: its words alone in the text colour, no rail. */ bare?: boolean; children: ReactNode } & ComponentPropsWithRef<"div">) {
  if (bare) return <div {...rest} className={cn("min-w-0 wrap-anywhere leading-normal text-foreground", RAIL_TEXT[size ?? "desktop"])} data-rail-progress="bare">{children}</div>;
  return <RailItem {...rest} mark={now ? "now" : "step"} link={link} size={size} className={cn(now && "opacity-100")} data-rail-progress={now ? "now" : "true"}><div className={cn("min-w-0 wrap-anywhere", now ? "text-foreground" : "text-subtle-foreground")}>{children}</div></RailItem>;
}

/** A step's mark in its box, one line of the rail's text high. */
function Mark({ mark }: { mark: RailMark }) {
  if (mark === "none") return null;
  if (mark === "step") return <span className="size-(--size-rail-dot) rounded-full bg-muted-foreground opacity-(--opacity-secondary)" />;
  if (mark === "now") return <span className="size-(--size-rail-dot) rounded-full bg-agent-working" data-rail-now="true" />;
  if (mark === "letter") return <MailIcon className="size-(--size-icon-sm) text-muted-foreground" />;
  if (mark === "done") return <CheckIcon className="size-(--size-icon-sm) text-success" />;
  if (mark === "stopped") return <span className="size-(--size-rail-dot) bg-destructive" />;
  return (
    <span className="flex size-(--size-icon-sm) items-center justify-center rounded-xs bg-secondary text-subtle-foreground">
      <PlusIcon className="size-full p-(--size-hairline)" strokeWidth={3} />
    </span>
  );
}

/** The marks that are dots, which the rail's line runs through; an icon keeps its room clear. */
const DOTS: ReadonlySet<RailMark> = new Set(["step", "now", "stopped"]);

/** The rail's line above or below a mark: a hairline where it joins a step, room alone where it does not. */
function Segment({ on, className }: { on: boolean; className: string }) {
  return <span className={cn("w-(--size-hairline) shrink-0", on && "bg-border", className)} />;
}

/**
 * The room a step keeps inside the rail, above its words with the rail's line above its mark (its half line to centre
 * the mark on the first line added), and below its words, which the line under the mark runs through. A plain step
 * keeps the rail's own step above when it joins the one before and leaves the rest to its row. A step that stands
 * `apart` keeps `--spacing-lg` from its neighbours: all of it where it joins one on the rail (above, unless the step
 * before stands apart and kept it, and below with the next step's own `--spacing-xs`), and what the row's
 * `--spacing-sm` leaves where it does not.
 */
const ROOM = {
  rail: { words: "pt-xs", line: "h-[calc(var(--spacing-xs)_+_(1lh_-_var(--size-icon-sm))_/_2)]" },
  plain: { words: "", line: "h-[calc((1lh_-_var(--size-icon-sm))_/_2)]" },
  apartJoined: { words: "pt-lg", line: "h-[calc(var(--spacing-lg)_+_(1lh_-_var(--size-icon-sm))_/_2)]" },
  apartAlone: { words: "pt-sm", line: "h-[calc(var(--spacing-sm)_+_(1lh_-_var(--size-icon-sm))_/_2)]" },
} as const;

function roomAbove(link: RailLink, apart: boolean): { words: string; line: string } {
  if (!link.above) return apart ? ROOM.apartAlone : ROOM.plain;
  return apart && !link.afterApart ? ROOM.apartJoined : ROOM.rail;
}

/**
 * One step on the rail: its mark centred on its first line, the rail's line to the step before and after it as `link`
 * says, and its words beside it, in the rail's caption size. A step that joins the one before keeps the rail's room
 * above itself, inside the rail, so the line runs on unbroken; one that does not takes the room its row is given. A
 * step that stands `apart` (a letter, operator 2026-12-05) keeps `--spacing-lg` from the rows above and below it, inside
 * the rail too (`ROOM`). It takes the props and the ref a hint's
 * trigger hands it, so a command behind it can show on hover.
 */
export function RailItem({ mark, link, apart = false, size = "desktop", children, className, ...rest }: { mark: RailMark; link: RailLink; apart?: boolean; size?: RailSize; children: ReactNode } & Omit<ComponentPropsWithRef<"div">, "children">) {
  const room = roomAbove(link, apart);
  return (
    // It grows to the bottom of the message row it stands in (one a taller face column sets), so the rail's line under
    // its mark meets the next step's with no gap.
    <div {...rest} className={cn("grid min-w-0 grow grid-cols-[var(--size-icon-sm)_1fr] gap-x-sm leading-normal text-muted-foreground opacity-(--opacity-rail-step) hover:opacity-100 focus-within:opacity-100", RAIL_TEXT[size], className)} data-rail-size={size} data-rail-mark={mark} data-rail-link={[link.above && "up", link.below && "down"].filter(Boolean).join(" ") || "alone"} data-rail-apart={apart || undefined}>
      <span aria-hidden="true" className="flex flex-col items-center" data-rail-gutter="true">
        {mark === "none" ? (
          <Segment on={link.above || link.below} className="flex-1" />
        ) : (
          <>
            <Segment on={link.above} className={room.line} />
            <span className="relative flex size-(--size-icon-sm) shrink-0 items-center justify-center">
              {/* A dot sits on the rail: the line runs on through its box, so the rail reads as one line (frame dqk_SRhC8M). */}
              {DOTS.has(mark) ? (
                <>
                  <Segment on={link.above} className="absolute top-0 left-1/2 h-1/2 -translate-x-1/2" />
                  <Segment on={link.below} className="absolute bottom-0 left-1/2 h-1/2 -translate-x-1/2" />
                </>
              ) : null}
              <span className="relative flex items-center justify-center" data-rail-mark-box="true">
                <Mark mark={mark} />
              </span>
            </span>
            <Segment on={link.below} className="flex-1" />
          </>
        )}
      </span>
      <div className={cn("min-w-0", room.words, apart && (link.below ? "pb-md" : "pb-sm"))}>{children}</div>
    </div>
  );
}

/**
 * A letter as a step on the rail (option B; option A of the letters in a conversation, operator 2026-12-04;
 * its look, operator 2026-12-05): its envelope, the other session in the subtle weight, one step under the answer's words (`name`, the screen's own chip,
 * else the name the record wrote, else `누군가` for a letter whose other side Hide cannot name, never an empty slot),
 * then, dim and in the words' own face, its kind, when it came (`at`) and a screen's own word (`trail`, Desk's `읽음`):
 * `release-check · 답장 · 06:15`; under it its first line at the body size, two lines at most; pressed, the whole
 * letter stands there, selectable, and folds again on the next press. It stands apart, `--spacing-lg` from the rows
 * above and below it. `name={false}` says the message it stands in is already its sender's (a bot's
 * thread's letter in that bot's message), so the name does not repeat it; a press on the name goes to that session.
 * `words` draws its text, the screen's own way of drawing the sessions and projects it names as their chips.
 */
export function RailLetter({ letter, open, onToggle, link, name, at = null, trail, words = plainWords, size }: { letter: Letter; open: boolean; onToggle: () => void; link: RailLink; name?: ReactNode | false; at?: number | null; trail?: ReactNode; words?: (text: string) => ReactNode; size?: RailSize }) {
  const { t } = useInterfaceTranslation();
  const peer = letterPeerName(letter.peer) ?? t("conversation.letter.someone");
  const shown = name === false ? null : (name ?? peer);
  const Chevron = open ? ChevronUpIcon : ChevronDownIcon;
  // The dim run after the name: each piece after a `·`, the first one too when a name stands before it.
  const pieces: ReactNode[] = [
    <span key="kind" data-letter-kind-word="true">{t(letter.kind ? LETTER_KIND_WORD[letter.kind] : "conversation.letter.kind.letter")}</span>,
    at === null ? null : <ClockWords key="at" at={at} />,
    trail ? <span key="trail" data-letter-trail="true">{trail}</span> : null,
  ].filter((piece) => piece !== null);
  return (
    <RailItem mark="letter" link={link} apart size={size} className="group/letter relative" data-conversation-letter={letter.direction} data-letter-kind={letter.kind ?? "letter"} data-letter-open={open ? "true" : undefined}>
      <RowOverlayButton hover={false} aria-label={t(letter.direction === "sent" ? "conversation.letter.sent" : "conversation.letter.received", { name: peer })} aria-expanded={open} onClick={onToggle} />
      <div className="pointer-events-none relative flex min-w-0 flex-col group-hover/letter:text-subtle-foreground">
        <p className="flex min-w-0 items-baseline gap-xs">
          {shown ? <span className={cn("pointer-events-auto min-w-0 max-w-1/2 shrink truncate font-semibold text-subtle-foreground group-hover/letter:text-foreground", size === "phone" && PHONE_REACH)} data-letter-peer="true">{shown}</span> : null}
          <span className="flex min-w-0 shrink-0 items-baseline gap-xs" data-letter-meta="true">
            {pieces.map((piece, index) => (
              <Fragment key={index}>
                {index > 0 || shown ? <span aria-hidden="true">·</span> : null}
                {piece}
              </Fragment>
            ))}
          </span>
          <Chevron aria-hidden="true" className={cn("size-(--size-icon-sm) shrink-0 self-center", !open && "opacity-0 group-hover/letter:opacity-100")} />
        </p>
        <p className={cn("min-w-0 whitespace-pre-wrap break-keep text-body leading-relaxed", open ? "pointer-events-auto select-text" : "line-clamp-2")} data-letter-text={open ? "true" : undefined} data-letter-body="true">{words(open ? letter.text : letter.first)}</p>
      </div>
    </RailItem>
  );
}

/**
 * A letter in a bot's conversation or thread, on one line (contract B15, drawing 17): its envelope, which way it went in one
 * word (`전함` words the bot passed on, `보냄`, `받음`), the other side (`name`, whose press goes there), then `note`, whether it
 * was read or its first line, and the chevron; pressed, the whole letter stands in a box under the line. It keeps the
 * rail's own step, as the calls around it do.
 */
export function RailLetterLine({ letter, tag, open, onToggle, link, name, note, words = plainWords, size }: { letter: Letter; tag: "told" | "sent" | "received"; open: boolean; onToggle: () => void; link: RailLink; name: ReactNode; note: ReactNode; words?: (text: string) => ReactNode; size?: RailSize }) {
  const { t } = useInterfaceTranslation();
  const Chevron = open ? ChevronDownIcon : ChevronRightIcon;
  const peer = letterPeerName(letter.peer) ?? t("conversation.letter.someone");
  return (
    <RailItem mark="letter" link={link} size={size} className="group/letter" data-conversation-letter={letter.direction} data-letter-kind={letter.kind ?? "letter"} data-letter-open={open ? "true" : undefined}>
      <div className="relative">
        <RowOverlayButton hover={false} aria-label={t(letter.direction === "sent" ? "conversation.letter.sent" : "conversation.letter.received", { name: peer })} aria-expanded={open} onClick={onToggle} />
        <p className="pointer-events-none relative flex min-w-0 items-baseline gap-[calc(var(--spacing-xs)+var(--spacing-xxs))]">
          <span className="shrink-0 font-semibold text-subtle-foreground" data-letter-tag={tag}>{t(`desk.letterTag.${tag}`)}</span>
          <span className="pointer-events-auto min-w-0 max-w-2/3 shrink-0 truncate text-foreground" data-letter-peer="true">{name}</span>
          <span className="min-w-0 truncate" data-letter-note="true">{note}</span>
          <Chevron aria-hidden="true" className="size-(--size-icon-sm) shrink-0 self-center" />
        </p>
      </div>
      {open ? <p className="mt-xs mb-xs min-w-0 whitespace-pre-wrap break-keep rounded-md border border-border bg-secondary px-md py-sm text-body leading-relaxed text-subtle-foreground select-text" data-letter-text="true" data-letter-body="true">{words(letter.text)}</p> : null}
    </RailItem>
  );
}

/**
 * A session's name pressed on the phone: a touch target tall (`--size-touch-target`), its line where it stood. The name and what
 * cuts it with `…` both take it, since what is cut is cut from the press too.
 */
export const PHONE_REACH = "-my-[calc((var(--size-touch-target)_-_1lh)_/_2)] py-[calc((var(--size-touch-target)_-_1lh)_/_2)]";

/** Each end's mark on the rail: a check for a finished turn, a step's grey dot for one cut short, a red square for an ended program. */
const END_MARK: Record<EndState, RailMark> = { done: "done", cut: "step", exited: "stopped" };

/**
 * A session's end as the rail's node (option B, in place of the line between two rules a message used to hold): a green
 * check for a turn that finished, a red square only for a session that really ended, its program gone, and a turn cut
 * short (interrupted, an error, a usage limit) a grey step like any other (operator 2026-12-05); then the session (`name`,
 * the screen's own chip, else the name Hide wrote), how it ended (`useEndWords`) and when, where Hide knows it, in the
 * line's own words: `release-check 차례 끊김 05:48`.
 */
export function RailEnd({ end, name, link, size }: { end: SessionEnd; name?: ReactNode; link: RailLink; size?: RailSize }) {
  const state = endState(end);
  const words = useEndWords(end);
  return (
    <RailItem mark={END_MARK[state]} link={link} size={size} data-conversation-end={state}>
      <p className="flex min-w-0 items-baseline gap-xs">
        <span className={cn("min-w-0 max-w-1/2 shrink truncate font-semibold text-subtle-foreground", size === "phone" && PHONE_REACH)} data-end-session="true">{name ?? end.session.name}</span>
        <span className="shrink-0" data-end-words="true">{words}</span>
        {end.atMs === null ? null : <ClockWords at={end.atMs} />}
      </p>
    </RailItem>
  );
}
