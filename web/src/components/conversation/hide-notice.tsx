// What Hide itself tells a session (its notifier's doorbell lines: a pull request merged, a wait met, a node ready), drawn
// as Hide's own log line and never as a speaker's message (operator 2026-12-06, Doop page `Hide가 에이전트에게 보낸 알림 · 봇과
// 다르게 (12-06)`, frames ⑥ E and ⑦ F): no face, no name head, no envelope; a small dot in the face column in its kind's
// colour, `Hide 진행`, its text on one line and its time at the line's end, small and muted. Notices one after another
// fold into one line, `Hide 알림 3개`, that unfolds into theirs. A session beside Desk, a pane's conversation and the
// phone's conversation draw it (`size="phone"`), never a copy.

import { ChevronDownIcon, ChevronRightIcon } from "lucide-react";
import type { ReactNode } from "react";
import type { LetterKind } from "../../desk";
import { useInterfaceTranslation } from "../../i18n/translator";
import { cn } from "../../lib/utils";
import { ThreadClock, useClockWords } from "../desk/thread-clock";
import { RowOverlayButton } from "../ui/row-button";
import { LETTER_KIND_WORD, type RailSize } from "./rail";
import type { Notice } from "./rows";
import { MESSAGE_GRID } from "./thread-message";

/**
 * A notice's dot by its kind, in the colours letters and status marks already carry: a request the warning of 내 차례, a
 * report the success green, a block the destructive red, and progress and the rest the working grey.
 */
const KIND_DOT: Record<LetterKind | "letter", string> = {
  request: "bg-warning",
  report: "bg-success",
  block: "bg-destructive",
  progress: "bg-status-working",
  reply: "bg-status-working",
  watch: "bg-status-working",
  letter: "bg-status-working",
};

/** The log line's reading size, as the rail reads: the desktop's caption, the phone's body text one step larger. */
const NOTICE_TEXT: Record<RailSize, string> = { desktop: "text-caption", phone: "text-body" };

/**
 * One line of the log: its lead in the face column, then the words, then the time at the end. Pressed, it does what
 * `onPress` says (its whole text, or the run's lines), reaching a finger's height on the phone.
 */
function LogLine({ lead, label, open, onPress, size, children, end, ...data }: { lead: ReactNode; label: string; open: boolean; onPress: () => void; size: RailSize; children: ReactNode; end: ReactNode } & Record<`data-${string}`, string | number | undefined>) {
  return (
    <div className={cn(MESSAGE_GRID, "group/notice relative py-xxs leading-normal text-muted-foreground", NOTICE_TEXT[size])} {...data}>
      <RowOverlayButton hover={false} reach={size === "phone" ? "touch" : "row"} aria-label={label} aria-expanded={open} onClick={onPress} />
      <span aria-hidden="true" className="pointer-events-none relative flex h-[1lh] items-center justify-center">{lead}</span>
      <div className="pointer-events-none relative flex min-w-0 items-baseline gap-sm group-hover/notice:text-subtle-foreground">
        {children}
        <span className="ml-auto shrink-0 pl-sm">{end}</span>
      </div>
    </div>
  );
}

/** The time span of a run of notices, `18:14–18:20`, one time when they share the minute. */
function Span({ from, to }: { from: number; to: number }) {
  const start = useClockWords(from);
  const end = useClockWords(to);
  return <span className="font-mono text-micro tabular-nums text-muted-foreground" data-notice-span="true">{start === end ? start : `${start}–${end}`}</span>;
}

/** One notice's log line: its kind's dot, `Hide 진행`, its text on one line (its whole text while `open`) and its time. */
export function NoticeLine({ notice, onToggle, size = "desktop" }: { notice: Notice; onToggle: () => void; size?: RailSize }) {
  const { t } = useInterfaceTranslation();
  const who = t("conversation.notice.from", { kind: t(notice.kind ? LETTER_KIND_WORD[notice.kind] : "conversation.letter.kind.letter") });
  return (
    <LogLine
      lead={<span className={cn("size-(--size-rail-dot) rounded-full", KIND_DOT[notice.kind ?? "letter"])} data-notice-dot={notice.kind ?? "letter"} />}
      label={`${who}: ${notice.first}`}
      open={notice.open}
      onPress={onToggle}
      size={size}
      end={notice.at === null ? null : <ThreadClock at={notice.at} />}
      data-conversation-notice={notice.kind ?? "letter"}
      data-notice-open={notice.open ? "true" : undefined}
    >
      <span className="shrink-0 font-semibold text-subtle-foreground" data-notice-from="true">{who}</span>
      <span className={cn("min-w-0 flex-1", notice.open ? "pointer-events-auto select-text whitespace-pre-wrap break-keep [overflow-wrap:anywhere]" : "truncate")} data-notice-text={notice.open ? "whole" : "line"}>{notice.open ? notice.text : notice.first}</span>
    </LogLine>
  );
}

/**
 * Notices Hide sent one after another, with nothing between (frame ⑦ F): one stands as its log line; several fold into
 * one line, a chevron, `Hide 알림 3개`, their texts cut on one line and their time span, which a press unfolds into each
 * notice's line and a press again folds. `onToggle` unfolds a notice's whole text by its key, `onToggleRun` the run.
 */
export function HideNotices({ notices, open, onToggle, onToggleRun, size = "desktop" }: { notices: readonly Notice[]; open: boolean; onToggle: (key: string) => void; onToggleRun: () => void; size?: RailSize }) {
  const { t } = useInterfaceTranslation();
  const lines = notices.map((notice) => <NoticeLine key={notice.key} notice={notice} onToggle={() => onToggle(notice.key)} size={size} />);
  if (notices.length === 1) return <div className="flex min-w-0 flex-col py-xs" data-conversation-notices={1}>{lines}</div>;
  const Chevron = open ? ChevronDownIcon : ChevronRightIcon;
  const timed = notices.filter((notice) => notice.at !== null);
  return (
    <div className="flex min-w-0 flex-col py-xs" data-conversation-notices={notices.length} data-notices-open={open ? "true" : undefined}>
      <LogLine
        lead={null}
        label={t("conversation.notice.run", { count: notices.length })}
        open={open}
        onPress={onToggleRun}
        size={size}
        end={timed.length ? <Span from={timed[0]!.at!} to={timed.at(-1)!.at!} /> : null}
        data-notices-head="true"
      >
        <span className="flex shrink-0 items-center gap-xxs self-center font-semibold text-subtle-foreground" data-notice-from="true">
          <Chevron aria-hidden="true" className="size-(--size-icon-sm) shrink-0" />
          {t("conversation.notice.many", { count: notices.length })}
        </span>
        <span className="min-w-0 flex-1 truncate" data-notices-texts="true">{notices.map((notice) => notice.first).join(" · ")}</span>
      </LogLine>
      {open ? lines : null}
    </div>
  );
}
