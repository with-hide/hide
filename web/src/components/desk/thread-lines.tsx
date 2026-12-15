// The threads started from one message of a bot's conversation, each one line under it (contract B5; drawing 00): its
// status mark, title, `#n` and pull request mark, what it does or says now, and the way on at its end. The whole line
// opens the thread at the right. A new thread not sent yet is a dashed line with the words written so far. The core
// decides a thread's state and mark; `talkLines.ts` says what the line reads from them.

import { ChevronRightIcon, CircleDashedIcon } from "lucide-react";
import { createContext, memo, useContext, useEffect, useMemo, useState, type ReactNode } from "react";
import { agentProductName } from "../../agentAdapters";
import { startBox, type ThreadStart } from "../../deskBoxes";
import { useTrayNames } from "../../deskComposer";
import { namedText } from "../../deskQuote";
import { lineAt, lineRetries, lineWords, shownLines, type LineAsk, type LineTone } from "../../talkLines";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import type { DeskJob, DeskLiveTurn, DeskThreadRow, SessionPull } from "../../snapshot";
import { sameData, useSteady } from "../../steady";
import { useShellStore } from "../../store";
import { useUiStore } from "../../ui";
import { RAIL_ELBOW } from "../agent-tree";
import { Elapsed } from "../elapsed";
import { FoundWash } from "../conversation/found-wash";
import type { RailSize } from "../conversation/rail";
import { EntryContextMenu } from "../entry-menu";
import { AgentPrMark } from "../pr-mark";
import { Button } from "../ui/button";
import { RowOverlayButton } from "../ui/row-button";
import { ThreadChildWork, type ChildWorkActions, type RowPulls } from "./thread-child-work";
import { AgoWords } from "./thread-clock";
import { ThreadMark } from "./thread-mark";
import { threadRowMenu, type ThreadRowAction } from "./thread-row-menu";
import { WorkingLine } from "./working-line";

/** What a press on a line does, each for its thread. */
export type ThreadLineActions = {
  onOpen: (thread: number) => void;
  /** `취소` on one waiting for a seat; absent where the screen takes no message back (the phone). */
  onCancel?: (thread: number) => void;
  /** `다시 시도` on one whose answer did not finish; absent where the screen sends none again (the phone). */
  onRetry?: (thread: number) => void;
  /** The line's right-click menu; absent where a line has none (the phone). */
  onMenu?: (row: DeskThreadRow, action: ThreadRowAction) => void;
  /** Where the lines of its missions and sessions press to. */
  child: (thread: number) => ChildWorkActions;
  pulls: RowPulls;
};

/** A press on a line the core refused, said where it was pressed until the next press. */
export type LineFailure = { thread: number; text: string };

const TONE: Record<LineTone, string> = { ask: "text-warning", read: "text-subtle-foreground", stop: "text-destructive", quiet: "text-muted-foreground" };

/** Where the words under a title start: after the status mark and the line's gap. */
const UNDER = "pl-[calc(var(--size-agent-mark)+var(--spacing-xs)+var(--spacing-xxs))]";

const NO_PULLS: readonly SessionPull[] = [];
const NO_MISSIONS: readonly string[] = [];

/**
 * A line's frame: the branch down from the message's words, turning to the line at its title's middle and running on to
 * the next one (`last` ends it), then the line itself, pressed whole behind what it holds.
 */
function LineFrame({ last, selected, label, onOpen, arrived = false, children, ...data }: { last: boolean; selected: boolean; label: string; onOpen: () => void; arrived?: boolean; children: ReactNode } & Record<`data-${string}`, string | number | undefined>) {
  const [lit, setLit] = useState(arrived);
  const phone = useContext(ThreadLineReads).size === "phone";
  return (
    <div className={cn("flex min-w-0", arrived && "motion-safe:animate-line-arrive")} {...data}>
      <span aria-hidden="true" className="relative w-lg shrink-0 opacity-(--opacity-secondary)">
        {last ? null : <span className="absolute inset-y-0 left-0 w-(--size-hairline) bg-lineage-rail" />}
        <span className={cn("absolute top-0 left-0 h-[calc(var(--spacing-xs)+var(--size-hairline)+var(--size-icon-lg)/2)] w-md", RAIL_ELBOW)} />
      </span>
      <div className={cn("group/line relative isolate min-w-0 flex-1 rounded-sm py-[calc(var(--spacing-xs)+var(--size-hairline))] pr-sm pl-xs", phone && PHONE_LINE, selected ? "bg-selected" : "hover:bg-accent")} data-desk-line-selected={selected ? "true" : undefined}>
        {lit ? <span className="motion-reduce:hidden"><FoundWash press={1} onEnd={() => setLit(false)} /></span> : null}
        <RowOverlayButton hover={false} aria-label={label} aria-current={selected ? "true" : undefined} className="rounded-sm" onClick={onOpen} data-desk-line-open="true" />
        <div className="pointer-events-none relative flex min-w-0 flex-col">{children}</div>
      </div>
    </div>
  );
}

/** A line's first row: its mark, its title and what stands beside it, then its end. */
function LineHead({ mark, title, tone, beside = null, end }: { mark: ReactNode; title: string; tone: "bold" | "plain" | "back"; beside?: ReactNode; end: ReactNode }) {
  return (
    <div className="flex h-(--size-icon-lg) min-w-0 items-center gap-[calc(var(--spacing-xs)+var(--spacing-xxs))]">
      {mark}
      <span className={cn("min-w-0 truncate text-body", tone === "bold" ? "font-semibold text-foreground" : tone === "plain" ? "font-medium text-foreground" : "font-medium text-subtle-foreground")} data-desk-line-title="true">{title}</span>
      {beside}
      <span className="flex-1" />
      {end}
      <ChevronRightIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-muted-foreground" />
    </div>
  );
}

/**
 * What the screen knows of a line's thread beside its row: its agent's turn now, and its 내 차례 line, read or not. `mission` is
 * what its mission does now in one line, where the screen draws that in place of the mission's own line (the phone, drawing 14).
 */
type LineFacts = { live: DeskLiveTurn | null; ask: LineAsk | null; resting: LineAsk | null; mission?: string | null };

/** Where the lines read what their rows do not carry, each a hook over one store: the window's, or the phone's, whose screen provides its own. */
export type ThreadLineSource = {
  size: RailSize;
  useFacts: (thread: number) => LineFacts;
  /** A new thread's words so far, and how many files its box holds. */
  useDraft: (start: ThreadStart) => { words: string; files: number };
};

/** The window's stores, which the desktop's conversation reads. */
const WINDOW_LINES: ThreadLineSource = {
  size: "desktop",
  useFacts: (thread) => ({
    live: useShellStore((s) => s.deskLive?.threads?.[String(thread)] ?? null),
    ask: useShellStore((s) => s.deskThreads?.asks.find((one) => one.thread === thread) ?? null),
    resting: useShellStore((s) => s.deskThreads?.resting?.find((one) => one.thread === thread) ?? null),
  }),
  // Read from its own box, so a key draws this line alone.
  useDraft: (start) => {
    const key = startBox(start);
    const draft = useUiStore((s) => s.deskBoxes[key]?.draft);
    const kept = useUiStore((s) => s.deskBoxes[key]?.kept.length ?? 0);
    const files = useTrayNames(key);
    return { words: draft ? namedText(draft.text, draft.mentions) : "", files: (files === "" ? 0 : files.split("\n").length) + kept };
  },
};

export const ThreadLineReads = createContext<ThreadLineSource>(WINDOW_LINES);

/** On the phone, which is sent no running turn, a turn counts from its thread's last message, the one it answers; a line is at least a finger's height, and a word beside it reaches as far without moving it. */
const PHONE_LINE = "min-h-(--size-touch-target)";
const PHONE_REACH = "-my-md py-md";

/**
 * One thread's line. While its agent works its second line is the conversation's own working line, Hide AI's words once
 * they came, with the time counting there; its missions and sessions at work hang under it, left out while the one thing
 * it says is what one of them asks.
 */
const ThreadLine = memo(function ThreadLine({ row, last, selected, arrived, jobs, failure, actions }: { row: DeskThreadRow; last: boolean; selected: boolean; arrived: Set<number>; jobs: Readonly<Record<string, DeskJob>>; failure: string | null; actions: ThreadLineActions }) {
  const { t } = useInterfaceTranslation();
  const number = row.number;
  // Drawn again (a fold, another page) it has arrived already.
  const [slides] = useState(() => arrived.has(number));
  useEffect(() => void arrived.delete(number), [arrived, number]);
  const facts = useContext(ThreadLineReads).useFacts(number);
  const line = <ThreadLineView row={row} last={last} selected={selected} slides={slides} jobs={jobs} failure={failure} facts={facts} actions={actions} />;
  const { onMenu } = actions;
  if (!onMenu) return line;
  return (
    <EntryContextMenu label={t("deskBots.row.menu")} title={row.title} items={() => threadRowMenu(row, t)} onSelect={(action) => onMenu(row, action)} data-desk-thread-menu={String(number)}>
      {line}
    </EntryContextMenu>
  );
}, sameData);

/** The line as drawn, from what it is given alone: a picture of one (the What's new window) gives it an example's. */
export function ThreadLineView({ row, last, selected = false, slides = false, jobs, failure = null, facts, actions }: { row: DeskThreadRow; last: boolean; selected?: boolean; slides?: boolean; jobs: Readonly<Record<string, DeskJob>>; failure?: string | null; facts: LineFacts; actions: Pick<ThreadLineActions, "onOpen" | "onCancel" | "onRetry" | "child" | "pulls"> }) {
  const { t } = useInterfaceTranslation();
  const number = row.number;
  const phone = useContext(ThreadLineReads).size === "phone";
  const { ask } = facts;
  const child = useSteady(actions.child)!;
  const { onCancel, onRetry } = actions;
  const words = lineWords(row, { ...facts, agent: agentProductName(row.agent) ?? "", jobs }, t);
  // What its mission does stands for the thread while the line itself says nothing more pressing.
  const mission = words.tone === "quiet" && words.turn === null ? (facts.mission ?? null) : null;
  const text = mission ?? words.text;
  const at = lineAt(row, words, ask);
  const pulls = actions.pulls.of(row) ?? NO_PULLS;
  const work = row.child_work && !(ask && (ask.ask.kind === "mission" || ask.ask.kind === "session")) ? row.child_work : null;
  const lines = useMemo(() => (work ? child(number) : null), [child, work !== null, number]);
  const strong = words.tone === "ask" || words.tone === "read";
  const back = !strong && words.tone !== "stop" && words.turn === null && row.state === "done" && !row.child_work;
  return (
    <LineFrame last={last} selected={selected} arrived={slides} label={`#${number} ${row.title}`} onOpen={() => actions.onOpen(number)} data-desk-line={number} data-desk-line-state={row.state} data-desk-line-tone={words.tone}>
      <LineHead
        mark={<ThreadMark row={row} data-desk-line-mark={row.mark ?? "none"} />}
        title={row.title}
        tone={strong ? "bold" : back ? "back" : "plain"}
        beside={(
          <>
            <span className="shrink-0 text-caption tabular-nums text-muted-foreground" data-desk-line-number="true">#{number}</span>
            {pulls.length > 0 ? <span className="pointer-events-auto relative -mx-xxs flex shrink-0 text-caption text-muted-foreground" data-desk-line-pr={number}><AgentPrMark agent={null} pulls={pulls} side="bottom" onOpen={(pull) => actions.pulls.onOpen(pull, number)} /></span> : null}
          </>
        )}
        end={(
          <span className="flex shrink-0 items-center gap-[calc(var(--spacing-xs)+var(--spacing-xxs))] text-caption text-muted-foreground">
            {failure ? <span className="text-warning" role="status" data-desk-line-failed="true">{failure}</span> : null}
            {at === null ? null : phone ? <Elapsed since={at} /> : <AgoWords at={at} />}
            {onCancel && row.state === "waiting" && row.blocked === null ? <LineAction name="cancel" label={t("desk.list.cancel")} onClick={() => onCancel(number)} /> : null}
            {onRetry && lineRetries(row) ? <LineAction name="retry" label={t("desk.action.retry")} onClick={() => onRetry(number)} /> : null}
          </span>
        )}
      />
      {words.turn ? (
        <span className={cn("flex min-w-0", UNDER)} data-desk-line-words="turn"><WorkingLine dense owl={false} phase={words.turn.phase} since={words.turn.phase === "waiting" ? null : words.turn.since ?? (phone ? row.last_at_unix_ms : null)} place={words.turn.place} line={words.turn.line} /></span>
      ) : text && !(work && words.tone === "quiet") ? (
        <span className={cn("min-w-0 truncate text-caption leading-normal", UNDER, TONE[words.tone])} data-desk-line-words={words.tone}>{text}</span>
      ) : null}
      {work && lines ? <ThreadChildWork work={work} asking={row.asking_missions ?? NO_MISSIONS} onThread={() => actions.onOpen(number)} actions={lines} /> : null}
    </LineFrame>
  );
}

function LineAction({ name, label, onClick }: { name: string; label: string; onClick: () => void }) {
  const { size } = useContext(ThreadLineReads);
  return <Button variant="text-link" size="inline" className={cn("pointer-events-auto relative text-caption text-subtle-foreground", size === "phone" && PHONE_REACH)} onClick={onClick} data-desk-line-action={name}>{label}</Button>;
}

/**
 * A new thread not sent yet (contract B6, drawing 07): a dashed ring, `새 스레드` and the words written so far; `지우기` lets
 * it go without a trace.
 */
function DraftLine({ start, last, selected, onOpen, onClear }: { start: ThreadStart; last: boolean; selected: boolean; onOpen: () => void; onClear: () => void }) {
  const { t } = useInterfaceTranslation();
  const draft = useContext(ThreadLineReads).useDraft(start);
  const words = draft.words.replace(/\s+/gu, " ").trim();
  return (
    <LineFrame last={last} selected={selected} label={t("desk.talk.new")} onOpen={onOpen} data-desk-line-draft={start.item}>
      <LineHead
        mark={<CircleDashedIcon aria-hidden="true" className="size-(--size-agent-mark) shrink-0 text-muted-foreground" />}
        title={t("desk.talk.new")}
        tone="back"
        end={<LineAction name="clear" label={t("desk.line.clear")} onClick={onClear} />}
      />
      <span className={cn("min-w-0 truncate text-caption leading-normal text-muted-foreground", UNDER)} data-desk-line-words="draft">{t("desk.talk.draft")} · {words || t("desk.list.files", { count: draft.files })}</span>
    </LineFrame>
  );
}

/**
 * The lines under one message, in the order they were opened, its unsent one last; from four on the finished ones fold
 * into `지난 스레드 n개 더 보기` (`shownLines`). One the bot opened while the conversation was drawn (`arrived`) slides in and
 * lights once.
 */
export function ThreadLines({ rows, draft, open, openDraft, arrived, jobs, failure, actions, onDraft, onClearDraft }: {
  rows: readonly DeskThreadRow[];
  /** The threads the bot opened since the conversation was drawn and no line has shown yet. */
  arrived: Set<number>;
  /** The message's new thread not sent yet, while its box holds anything. */
  draft: ThreadStart | null;
  /** The thread open at the right, whose line stands on the selection. */
  open: number | null;
  /** The message's new thread stands open at the right. */
  openDraft: boolean;
  jobs: Readonly<Record<string, DeskJob>>;
  failure: LineFailure | null;
  actions: ThreadLineActions;
  onDraft: (start: ThreadStart) => void;
  onClearDraft: (start: ThreadStart) => void;
}) {
  const { t } = useInterfaceTranslation();
  const [unfolded, setUnfolded] = useState(false);
  const { shown, folded } = shownLines(rows, open, unfolded);
  const more = folded > 0 || unfolded;
  return (
    <div className="mt-xxs flex min-w-0 flex-col" data-desk-lines={rows.length}>
      {shown.map((row, index) => (
        <ThreadLine key={row.number} row={row} last={index === shown.length - 1 && !draft} selected={open === row.number} arrived={arrived} jobs={jobs} failure={failure?.thread === row.number ? failure.text : null} actions={actions} />
      ))}
      {draft ? <DraftLine start={draft} last selected={openDraft} onOpen={() => onDraft(draft)} onClear={() => onClearDraft(draft)} /> : null}
      {more ? (
        <Button variant="text" size="inline" className="mt-xxs self-start pl-lg text-caption text-subtle-foreground" aria-expanded={unfolded} onClick={() => setUnfolded(!unfolded)} data-desk-lines-more={folded}>
          {unfolded ? t("desk.list.postLess") : t("desk.line.more", { count: folded })}
        </Button>
      ) : null}
    </div>
  );
}
