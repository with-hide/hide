// What a thread's one line looks like wherever it is listed: its mark, its title and what stands at its end, then under
// the title what it does or says (contract B5, B17, B19, B20; drawings 00, 01, 10, 18). The conversation's lines
// (`thread-lines.tsx`) and the rows of 개요, `모든 스레드` and `외부 대화` (`thread-row.tsx`) are this in frames of their
// own, each naming its parts (`name`) and saying where it stands (`place`), which is all that differs.

import { createContext, useContext, useMemo, type ReactNode } from "react";
import { deviceAtWork } from "../../deviceBots";
import { asksIn } from "../../botTalk";
import { threadAuto, type ThreadAuto } from "../../autoCard";
import { useWordsIn } from "../../automationMarks";
import { whenText } from "../../automationWords";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import type { DeskLiveTurn, DeskThreadAsk, DeskThreadRow } from "../../snapshot";
import { useShellStore } from "../../store";
import { lineAt, lineRetries, type LineAsk, type LineTone, type LineWords } from "../../talkLines";
import { Button } from "../ui/button";
import { FoundWords } from "./desk-chat";
import { AgoWords, ThreadTime } from "./thread-clock";
import { AutomationBotFace, BotFace, type DeskBotFaceOf } from "../bot-mark";
import { AutoKindIcon } from "./auto-card";
import { WorkingLine } from "./working-line";

/** Under a message in the conversation (on the phone too, where a word beside the line reaches a finger's height), in a list at the right, or in the phone's list at a finger's size. */
export type FacePlace = "line" | "phone-line" | "row" | "phone";

const WEIGHT = { bold: "font-semibold text-foreground", plain: "font-medium text-foreground", back: "font-medium text-subtle-foreground" } as const;
/**
 * Under a message a thread's title is in the subtle grey, so its lines stand apart from the message's own words; it is
 * white and bold only while the thread has something for the operator (operator 2026-12-18).
 */
const LINE_WEIGHT: Record<keyof typeof WEIGHT, string> = { bold: WEIGHT.bold, plain: "font-normal text-subtle-foreground", back: "font-normal text-subtle-foreground" };

const LINE = {
  head: "h-(--size-icon-lg) items-center gap-[calc(var(--spacing-xs)+var(--spacing-xxs))]", title: "text-body", small: "text-caption leading-normal",
  under: "pl-[calc(var(--size-agent-mark)+var(--spacing-xs)+var(--spacing-xxs))]", end: "gap-[calc(var(--spacing-xs)+var(--spacing-xxs))]", read: "text-subtle-foreground",
  // Past the agent's logo too, where a line draws one beside its mark.
  logoUnder: "pl-[calc(var(--size-agent-mark)+var(--size-agent-badge-compact)+(var(--spacing-xs)+var(--spacing-xxs))*2)]",
  inline: true,
  weights: LINE_WEIGHT,
};
/**
 * `under` sets what is said where the title starts: past the mark and the gap after it, and past the logo (`logoUnder`)
 * where one stands. `inline` is a line under a message, which says its replies and how long ago after its number, as the
 * reply bar under a post said them (`답글 1 · 12분 전`, operator 2026-12-06 and 2026-12-18), its end holding only what is pressed.
 */
const PLACE: Record<FacePlace, { head: string; title: string; small: string; under: string; logoUnder?: string; end: string; read: string; press?: string; inline?: boolean; weights?: Record<keyof typeof WEIGHT, string> }> = {
  line: LINE,
  "phone-line": { ...LINE, press: "-my-md py-md" },
  row: { head: "items-start gap-sm", title: "text-body", small: "text-caption", under: "pl-[calc(var(--size-icon)+var(--spacing-sm))]", logoUnder: "pl-[calc(var(--size-icon)+var(--size-agent-badge-compact)+var(--spacing-sm)*2)]", end: "h-lh max-w-[45%] gap-xs", read: "text-muted-foreground" },
  // A bot's face beside the mark (PRD bot-to-bot-talk 3) moves the words under it past the face too, as the desktop row's logo does.
  phone: { head: "items-start gap-sm", title: "text-subhead", small: "text-body", under: "pl-[calc(var(--size-icon)+var(--spacing-sm))]", logoUnder: "pl-[calc(var(--size-icon)+var(--size-agent-badge-compact)+var(--spacing-sm)*2)]", end: "h-lh max-w-[45%] gap-xs", read: "text-muted-foreground" },
};
/** What a line says: as `talkLines.ts` words it, or the words of a thread not sent yet (`draft`). */
export type FaceWords = Omit<LineWords, "tone"> & { tone: LineTone | "draft" };
const TONE: Record<Exclude<FaceWords["tone"], "read">, string> = { ask: "text-warning", stop: "text-destructive", quiet: "text-muted-foreground", draft: "text-muted-foreground" };

/** What a press at a line's end does in place of opening the thread. */
export type FaceAction = { name: "cancel" | "retry" | "clear"; label: string; onPress: () => void };

/**
 * Where a thread's line reads the automations that wake it, a hook over one store: the window's, or the phone's, which its
 * screens provide; and the zone their times are read in.
 */
export type ThreadAutoReads = { useAuto: (thread: number | undefined) => ThreadAuto | null; useZone: () => string | undefined };
export const ThreadAutos = createContext<ThreadAutoReads>({
  // The store's list itself, and the mark worked out once per list: a selector that made the mark would hand back a new
  // object on every read, and two marked rows on one screen would redraw each other without end.
  useAuto: (thread) => {
    const items = useShellStore((s) => s.automations?.items);
    return useMemo(() => (thread === undefined || !items ? null : threadAuto(thread, items)), [thread, items]);
  },
  useZone: () => useShellStore((s) => s.automations?.zone),
});

/** An opened thread's ↻ or ◷ beside its title, as its line has it (S2, S5, S12, S15); nothing for a thread no automation keeps. */
export function ThreadAutoMark({ thread, className }: { thread: number; className?: string }) {
  const auto = useContext(ThreadAutos).useAuto(thread);
  return auto ? <AutoKindIcon kind={auto.kind} className={cn("shrink-0 self-center text-subtle-foreground", className)} /> : null;
}

/**
 * The bot's face beside a thread's mark on its row of the operator's lists, wearing ↻ or ◷ at its lower right while an
 * automation keeps the thread, whatever the thread does now, so the operator's own work and an automation's read apart at a
 * glance (operator 2026-12-23); the face alone for any other thread.
 */
export function ThreadBotFace({ thread, bot }: { thread: number; bot: DeskBotFaceOf }) {
  const { t } = useInterfaceTranslation();
  const auto = useContext(ThreadAutos).useAuto(thread);
  if (!auto) return <BotFace bot={bot} size="mark" />;
  return (
    <>
      <AutomationBotFace bot={bot} kind={auto.kind} size="mark" />
      <span className="sr-only">{t("automationScreen.look.kindRepeat")}</span>
    </>
  );
}

/** `◷ 다음 19:00` after a follow-up's number (S15, 정한 것 28): when the bot wakes the thread next. */
function NextWake({ auto, small }: { auto: ThreadAuto; small: string }) {
  const reads = useContext(ThreadAutos);
  const words = useWordsIn(reads.useZone());
  if (auto.kind !== "clock" || auto.next === null) return null;
  return (
    <span className={cn("flex shrink-0 items-center gap-xxs text-muted-foreground", small)} data-desk-thread-next={auto.next}>
      <AutoKindIcon kind="clock" />
      {words.t("autoCard.threadNext", { when: whenText(auto.next, words.now, words.zone, words.language, words.t) })}
    </span>
  );
}

export function ThreadFace({ name, place, mark, logo = null, title, weight = "plain", number, beside, says = null, wordless = false, row, ask = null, found = null, failure = null, lead = null, action = null, end = null, mine = false }: {
  /** What its parts are named by: `data-<name>-title`, `-words`, `-failed` and `-action`. */
  name: "desk-line" | "desk-thread-row";
  place: FacePlace;
  mark: ReactNode;
  /** The logo of the agent that runs it, beside its mark, where the place draws one. */
  logo?: ReactNode;
  title: string;
  weight?: keyof typeof WEIGHT;
  /** The lasting conversation, hotkey and unsent drafts have no visible number. */
  number?: number;
  beside?: ReactNode;
  /** What it does or says. */
  says?: FaceWords | null;
  /** The lines of its work stand where its words would: only its time reads from `says`. */
  wordless?: boolean;
  /** A thread beyond the listed rows can have just its question. A draft has neither. */
  row?: DeskThreadRow;
  ask?: LineAsk | null;
  /** The line of it a find's words stand in, and the words, lit in it, in place of what it says. */
  found?: { text: string; term: string } | null;
  failure?: string | null;
  /** Before the action at its end, and after it. */
  lead?: ReactNode;
  action?: FaceAction | null;
  end?: ReactNode;
  /**
   * A line under the operator's own bubble (Doop frame 23 section 3, A): my words are its title, so it draws none and
   * stands at the right, `답글 n · #n · time` after its mark and logo, what it says under them at the right too.
   */
  mine?: boolean;
}) {
  const { t } = useInterfaceTranslation();
  const look = PLACE[place];
  const auto = useContext(ThreadAutos).useAuto(row?.number);
  const at = row ? lineAt(row, says, ask) : ask?.since_unix_ms;
  const running = !!says?.turn || (row?.state === "working" && !ask);
  const part = (of: string, value: string) => ({ [`data-${name}-${of}`]: value });
  const under = mine ? "text-right" : logo && look.logoUnder ? look.logoUnder : look.under;
  // A turn counts its time; at rest a line says how long ago, so a reply from three days ago does not read as today's.
  const time = at === undefined ? null : (
    <span className={cn("shrink-0 whitespace-nowrap tabular-nums", look.small)} {...part("end", running ? "worked" : "ago")}>{look.inline && !running ? <AgoWords at={at} /> : <ThreadTime at={at} running={running} />}</span>
  );
  const replies = look.inline && row && row.replies > 0 ? (
    <span className="shrink-0 font-semibold text-subtle-foreground" {...part("replies", String(row.replies))}>{t("desk.list.replies", { count: row.replies })}</span>
  ) : null;
  const dot = <span aria-hidden="true">·</span>;
  const numbered = number !== undefined && row?.source !== "hotkey" && row?.source !== "conversation" ? <span className={cn("shrink-0 tabular-nums text-muted-foreground", look.small)} {...part("number", "true")}>#{number}</span> : null;
  return (
    <>
      <div className={cn("flex min-w-0", look.title, look.head, mine && "justify-end")}>
        {mark}
        {logo}
        {/* ↻ before the title; ◷ stands after the number with its next time (NextWake), before the title only once it has none. */}
        {auto && (auto.kind === "repeat" || auto.next === null) ? <AutoKindIcon kind={auto.kind} className={cn("-mr-xxs text-subtle-foreground", look.inline ? "" : "self-center")} /> : null}
        {mine ? null : <span className={cn("min-w-0 truncate", (look.weights ?? WEIGHT)[weight])} {...part("title", "true")}>{title}</span>}
        {mine ? null : numbered}
        {auto && !mine ? <NextWake auto={auto} small={look.small} /> : null}
        {mine ? null : beside}
        {look.inline && (replies || time || mine) ? (
          <span className={cn("flex shrink-0 items-center gap-xs text-muted-foreground", look.small)}>
            {mine ? <>{replies}{replies && numbered ? dot : null}{numbered}{auto ? <NextWake auto={auto} small={look.small} /> : null}{beside}</> : replies ? <>{dot}{replies}</> : null}
            {time ? <>{mine && !replies && !numbered ? null : dot}{time}</> : null}
          </span>
        ) : null}
        <span className={cn("flex shrink-0 items-center text-muted-foreground", !mine && "ml-auto", look.end)}>
          {failure ? <span className={cn("truncate text-warning", look.small)} role="status" {...part("failed", "true")}>{failure}</span> : null}
          {lead}
          {action ? <Button variant="text-link" size="inline" className={cn("pointer-events-auto relative shrink-0 text-subtle-foreground", look.small, look.press)} onClick={action.onPress} {...part("action", action.name)}>{action.label}</Button> : null}
          {look.inline ? null : time}
          {end}
        </span>
      </div>
      {found ? <span className={cn("truncate text-muted-foreground", look.small, under)} {...part("words", "found")}><FoundWords text={found.text} term={found.term} /></span>
        : wordless || !says ? null
          : says.text ? <span className={cn("min-w-0 truncate", look.small, under, says.tone === "read" ? look.read : TONE[says.tone])} {...part("words", says.tone)}>{says.text}</span>
            : says.turn ? <span className={cn("flex min-w-0", under, mine && "justify-end")} {...part("words", "turn")}><WorkingLine dense className={place === "phone" ? look.small : undefined} phase={says.turn.phase} since={null} place={says.turn.place} line={says.turn.line} /></span> : null}
    </>
  );
}

/** What the window knows of a thread beside its row: its agent's turn now, and its 내 차례 line, read or not. */
export type ThreadFacts = { live: DeskLiveTurn | null; ask: DeskThreadAsk | null; resting: DeskThreadAsk | null };

export function useThreadFacts(thread: number): ThreadFacts {
  const live = useShellStore((s) => s.deskLive?.threads?.[String(thread)] ?? null);
  // A guest's card stands in the thread it takes part in (PRD bot-to-bot-talk 5).
  const ask = useShellStore((s) => s.deskThreads?.asks.find((one) => asksIn(one, thread)) ?? null);
  const resting = useShellStore((s) => s.deskThreads?.resting?.find((one) => asksIn(one, thread)) ?? null);
  return { live, ask, resting };
}

/** `취소` on a thread that waits for a seat here, `다시 시도` on one whose answer did not finish; none where its list offers neither. */
export function useFaceAction(row: DeskThreadRow, presses: { onCancel?: (thread: number) => void; onRetry?: (thread: number) => void }): FaceAction | null {
  const { t } = useInterfaceTranslation();
  const { onCancel, onRetry } = presses;
  if (row.state === "waiting" && row.blocked === null && !deviceAtWork(row)) return onCancel ? { name: "cancel", label: t("desk.list.cancel"), onPress: () => onCancel(row.number) } : null;
  return lineRetries(row) && onRetry ? { name: "retry", label: t("desk.action.retry"), onPress: () => onRetry(row.number) } : null;
}
