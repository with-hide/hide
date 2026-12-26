import { ArrowUpRightIcon, ChevronDownIcon, ChevronUpIcon, TerminalIcon, XIcon } from "lucide-react";
import { useState, type ReactNode } from "react";
import { useAgentLogosShown } from "../../agentLogoMode";
import { AgentRowMark } from "../../AgentRowMark";
import { QUIET_LINE_TONE, detailLine, lineParts, lineTone, markTone, ownSentence, sidebarLine } from "../../agentRow";
import { botStarter } from "../../bots";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import { markdownPlainText } from "../../markdownPlain";
import type { AgentRow } from "../../snapshot";
import { AgentRecordTitle } from "../agent-record-title";
import { Elapsed, useElapsed } from "../elapsed";
import { useAwayAsks, type AskLine } from "../open-asks";
import { RowLineText } from "../row-line-text";
import { SessionRowBody } from "../session-row";
import { StatusMark } from "../status-mark";
import { SubagentLine, SubagentMoreLine, subagentWords } from "../subagent-row";
import { Button } from "../ui/button";
import { useEscapeLayer } from "../ui/layer";
import { RowButton, RowOverlayButton } from "../ui/row-button";
import { Unfold } from "../ui/unfold";
import { Hint } from "../ui/tooltip";
import { ViewRow, viewColumns, type TrayViews } from "./output-shelf";
import type { RunningChild, RunningItem, RunningWork } from "./running-work";
import type { DeskSessionRef } from "../../desk";

const NO_GONE: ReadonlySet<string> = new Set();
// One row is two lines of the question at most, with room above and below;
// the list is three rows tall and scrolls past that.
const LIST_HEIGHT = "max-h-[calc((2lh+var(--spacing-xs)*2)*3)]";
/** On the phone a list in the tray takes under a third of what the keyboard leaves of the screen, so the talk and the box stay in view while the box is written in. */
export const PHONE_LIST_HEIGHT = "max-h-[min(calc(12lh+var(--spacing-lg)),calc(var(--phone-viewport-height,100vh)*0.3))]";

/**
 * Where a head row's words start (`TrayLead`): past the row's edge, the mark column and the gap after it. The rows a
 * head unfolds start there, so they read as that head's group (one-regular.html ③, operator 2026-12-07).
 */
const WORDS_START = "pl-[calc(var(--spacing-md)+var(--size-agent-mark)+var(--spacing-xs))]";
/**
 * The end of every line of the tray, a question's `×` (`Button size="icon-xs"`: an `--size-icon-sm` icon inside
 * `p-xxs`) and a head row's `⌄`, `⌃` or `↗` alike, or held empty, so they stand in one column at one right edge with
 * the time just left of it on every line (operator 2026-12-07). `TRAY_END_ROW` is the row's right padding before it.
 */
const TRAY_END = "flex shrink-0 p-xxs";
const TRAY_END_ROW = "pr-xs";
/**
 * One kind's fold, the same rule for 확인할 것, 볼 것 and 도는 중: only several fold, so a kind that drops to one item
 * reads folded and holds no Esc layer, which would otherwise swallow the next Esc; unfolded, Esc folds it first.
 */
function useTrayFold(several: boolean): [boolean, () => void] {
  const [unfolded, setUnfolded] = useState(false);
  const open = several && unfolded;
  useEscapeLayer(open, () => setUnfolded(false));
  return [open, () => setUnfolded(!open)];
}

/** On the phone every row of the tray is a finger's height. */
const TOUCH_PRESS_ROWS = "[&_[data-tray-head]]:shrink-0 [&_[data-tray-head]]:min-h-(--size-touch-target) [&_[data-desk-view-row]]:min-h-(--size-touch-target) [&_[data-running-row]]:min-h-(--size-touch-target)";
/** And so is a press inside a row, both ways. */
const TOUCH = "min-h-(--size-touch-target) min-w-(--size-touch-target)";

/** A row under a head: from the head's words, closer together than the heads (`py-xs`, a head's `py-sm`). */
const GROUP_ROW = cn(WORDS_START, "pr-md py-xs");

/** On the phone (`folded`) the tray gives its room to the conversation: one line of it stays, and a press on that opens it (`useOverBoxFold`). */
export type BoxFold = { folded: boolean; onUnfold: () => void };

/**
 * The questions Hide found for the session, a tray behind the input box's top
 * edge (Doop N3 가): as wide as the box, rounded at the top only, its bottom
 * (`pb-md`, pulled back by `-mb-md`) tucked under the box, which keeps its own
 * border and stands over it, so the two read as one unit. It is mounted in the
 * box's own column, directly over the box: a session's (`ThreadView`), and a
 * Hide Bot thread's (`ThreadReplies`), whose one question its page names, read
 * or not, until answered or folded (final.html 4). It lists
 * the same list 내 차례 reads (`open_asks`), oldest first, each in the one
 * sentence Hide AI wrote for it, the row's and 내 차례's own words (two lines
 * at most), the agent's own sentence on a rest over it, with when it was
 * asked and `×`. The
 * question colour (`--open-ask`) is only on `확인할 것` and each row's dot. It only
 * shows: the answer is typed in the box below, and an agent's own choice card
 * stays in the conversation. Pressing a question goes to the message it was
 * asked in and lights its sentence (`onGo`); `lit` is the one lit now, and
 * `gone` the ones whose message the conversation no longer holds (Doop N3b
 * 가): their words read dim and whole, end in a dim `대화에 없음`, their dot is
 * a hollow ring, and pressing them does nothing. `×` is 무시하기, which
 * takes the question out of 내 차례 and leaves it struck through with 되돌리기
 * while this session stays open (`useAwayAsks`). Every kind of the tray keeps one rule (one-regular.html, operator
 * 2026-12-07), a Hide Bot thread's and a session's alike: one is its own row, a press acting on it at once; several
 * stand under one head row (`TrayHead`), `확인할 것 N · first question ⌄`, the same row folded and unfolded, a press on
 * it unfolding them under it from its words' start, one row each in a list three rows tall that scrolls inside, so the
 * input box below never moves for it, and folding them again, as Esc does; a hairline stands only between kinds.
 * `running` is what the session still runs (`RunningTray`), which
 * shares the tray: under the questions past a hairline (frame ⑥ of the page `입력칸 위 · 도는 서브에이전트·백그라운드`),
 * or alone, the tray standing while either has something to say.
 */
export function ThreadAsks<C extends RunningChild = AgentRow>({ over = null, asks, onGo, onSet, onAnswer, answering = null, lit = null, gone = NO_GONE, views, running, tucked = true, fold }: {
  /** What stands first in the tray in place of its own questions: a bot's main box's `확인할 것` (`useChecksTray`). */
  over?: ReactNode;
  asks: readonly AskLine[];
  /**
   * Tucked behind the box's top edge, as over Desk's square box (the default); not over the phone's round reply field, whose
   * ends would leave the tray's corners showing behind it: there the tray is a whole box of its own just over the field, which
   * scrolls inside when its place is shorter than it.
   */
  tucked?: boolean;
  /** Over the phone's field, how the tray folds: a question to its words and `답하기`, with none the first line of what there is. */
  fold?: BoxFold;
  onGo: (ask: AskLine) => void;
  /** 무시하기 and 되돌리기, as 내 차례 does it; without it (a computer that keeps no fold from a phone) a question has no `×`. */
  onSet?: (id: string, status: "open" | "dismissed") => void;
  /** `답하기`: the box under the tray answers the question with its next message; without it a question offers none. */
  onAnswer?: (ask: AskLine) => void;
  /** The question the box answers now, whose row stays lit. */
  answering?: string | null;
  lit?: string | null;
  /** The questions whose message the conversation no longer holds (`askPlace`). */
  gone?: ReadonlySet<string>;
  /**
   * What the session still runs, drawn under the questions in the same tray (`RunningTray`): every screen with a tray
   * hands it, null where nothing runs or the screen has no list of it yet, so none can leave it out.
   */
  running: TrayRunning<C> | null;
  /**
   * The Views the session, or the thread's sessions, opened that the operator has not looked at (`ViewsTray`), between
   * the questions and the running work: every screen with a tray hands the list its head's `뷰 N` chip draws, null where
   * there is none, so none can leave it out.
   */
  views: TrayViews | null;
}) {
  const { t } = useInterfaceTranslation();
  const { lines, isAway, putAway, bringBack } = useAwayAsks(asks, (ids, status) => ids.forEach((id) => onSet?.(id, status)));
  // While the list is unfolded, Esc folds it first, before it reaches what is under it (■'s stop beside Hide Bot).
  const [listOpen, toggleList] = useTrayFold(lines.length > 1);
  const first = lines[0];
  const toLook = views && views.toLook.length > 0 ? views : null;
  if (over === null && !first && !toLook && !running) return null;
  const open = lines.filter((ask) => !isAway(ask.id));
  const several = lines.length > 1;
  const folded = fold?.folded ?? false;
  // The question the box answers stands over its words already, so the line is the next one's.
  const waiting = open.filter((ask) => ask.id !== answering);
  const next = waiting[0] ?? (open.length === 0 ? first : undefined);
  if (folded && over === null && !next && !toLook && !running) return null;
  // The first kind there is keeps the tray's one line, which opens all of it; the others fold away whole.
  const kinds = [over !== null, first !== undefined, toLook !== null, running !== null].filter(Boolean).length;
  const lead = over !== null ? "over" : (folded ? next : first) ? "asks" : toLook ? "views" : "running";
  const line = (kind: typeof lead, node: ReactNode) => (fold && kind !== lead ? <Unfold open={!folded}>{node}</Unfold> : node);
  const kept = (kind: typeof lead) => (folded && kind === lead && fold ? { onUnfold: fold.onUnfold, alone: kinds === 1 } : null);
  const answerOf = (ask: AskLine) => (onAnswer && !ask.answeredThere && !ask.untilAnswered ? () => onAnswer(ask) : null);
  const row = (ask: AskLine, inList: boolean) => (
    <AskRow
      fold={inList ? null : (kept("asks")?.onUnfold ?? null)}
      ask={ask}
      inList={inList}
      away={isAway(ask.id)}
      lit={lit === ask.id || answering === ask.id}
      touch={!tucked}
      onAnswer={answerOf(ask)}
      gone={gone.has(ask.id)}
      onGo={() => onGo(ask)}
      onAway={onSet && !ask.untilAnswered ? () => putAway(ask) : null}
      onBack={() => bringBack(ask.id)}
    />
  );
  return (
    <div className={tucked ? "shrink-0 -mb-md" : "mb-xs flex min-h-0 flex-col"}>
      <div
        className={cn("flex min-w-0 flex-col overflow-hidden border bg-code-block text-body", over === null ? "border-hairline" : "border-hairline has-[[data-desk-checks-head]]:border-warning/50 has-[[data-tray-folded-ask]]:border-warning/50", tucked ? "rounded-t-lg border-b-0 pb-md" : cn("min-h-0 overflow-y-auto overscroll-contain rounded-lg", TOUCH_PRESS_ROWS))}
        data-desk-thread-asks={open.length}
        data-desk-thread-asks-open={several ? String(listOpen) : undefined}
        data-tray-folded={folded ? "true" : undefined}
        // A press on it leaves the cursor in the words, so the phone's keyboard stays while what was pressed opens.
        onMouseDown={tucked ? undefined : (event) => event.preventDefault()}
      >
        {over}
        {over !== null && (toLook || running) ? line("asks", <TrayRule />) : null}
        {!first ? null : line("asks", !several ? (
          row(first, false)
        ) : (
          <>
            {folded && next ? (
              <FoldedAsk said={next.text} more={Math.max(0, waiting.length - 1)} away={isAway(next.id)} onUnfold={() => { fold?.onUnfold(); if (!listOpen) toggleList(); }} onAnswer={isAway(next.id) ? null : answerOf(next)} data-desk-thread-ask-answer={next.id} />
            ) : (
              <TrayHead
                open={listOpen}
                onPress={toggleList}
                mark={<StatusMark mark="turn" read={open.length === 0} />}
                lead={<span className={open.length > 0 ? "text-open-ask" : "text-muted-foreground"} data-desk-thread-ask-lead="true">{open.length > 0 ? t("desk.asks.count", { count: open.length }) : t("desk.ask.question")}</span>}
                // On the phone the questions under it say themselves, each across the box.
                words={listOpen && !tucked ? null : <span className={cn((isAway(first.id) || gone.has(first.id)) && "text-muted-foreground", isAway(first.id) && "line-through")} title={asked(first)}>{first.text}</span>}
                data-desk-thread-asks-head={lines.length}
              />
            )}
            {listOpen ? (
              <Folding fold={fold}>
                <ol className={cn("min-w-0 overflow-y-auto", tucked ? LIST_HEIGHT : cn(PHONE_LIST_HEIGHT, "overscroll-contain"))} data-desk-thread-asks-list={lines.length}>
                  {lines.map((ask) => <li key={ask.id} className={cn("min-w-0", !tucked && "border-t border-hairline")}>{row(ask, true)}</li>)}
                </ol>
              </Folding>
            ) : null}
          </>
        ))}
        {toLook ? line("views", <>{first && !kept("views") ? <TrayRule /> : null}<ViewsTray {...toLook} fold={fold} kept={kept("views")} /></>) : null}
        {running ? line("running", <>{(first || toLook) && !kept("running") ? <TrayRule /> : null}<RunningTray {...running} fold={fold} kept={kept("running")} /></>) : null}
      </div>
    </div>
  );
}

/** The one line of the tray a kind keeps while the tray is folded: the press that opens the tray, and whether the tray holds nothing else (`BoxFold`). */
type KeptLine = { onUnfold: () => void; alone: boolean };

/** A list under a head that folds away with the tray, its height moving; over a box that never folds it is the list alone. */
export function Folding({ fold, children }: { fold: BoxFold | undefined; children: ReactNode }) {
  return fold ? <Unfold open={!fold.folded}>{children}</Unfold> : children;
}

/** A question of a folded tray: its words on one line, how many more wait, and `답하기`; a press anywhere else on it opens the tray. */
export function FoldedAsk({ said, more, away = false, onUnfold, onAnswer, ...answer }: { said: string; more: number; away?: boolean; onUnfold: () => void; onAnswer: (() => void) | null } & Record<`data-${string}`, string | number | undefined>) {
  const { t } = useInterfaceTranslation();
  return (
    <div className={cn("relative flex min-w-0 shrink-0 items-center gap-sm pl-md", TOUCH, onAnswer ? TRAY_END_ROW : "pr-md")} data-tray-folded-ask="true">
      <RowOverlayButton className="rounded-none" aria-label={said} aria-expanded={false} onClick={onUnfold} data-tray-unfold="true" />
      <span aria-hidden="true" className="pointer-events-none relative flex shrink-0 items-center"><StatusMark mark="turn" read={away} /></span>
      <span className={cn("pointer-events-none relative min-w-0 flex-1 truncate text-subhead", away ? "text-muted-foreground line-through" : "text-foreground")}>{said}</span>
      {more > 0 ? <span className="pointer-events-none relative shrink-0 text-caption text-muted-foreground">{t("agents.line.lookOthers", { count: more })}</span> : null}
      {onAnswer ? <Button variant="text" size="inline" className={cn("relative shrink-0 px-xs text-body", TOUCH)} onClick={onAnswer} {...answer}>{t("desk.asks.answer")}</Button> : null}
    </div>
  );
}

/** The hairline between the tray's kinds, inset to the words' edges; never between a head and its own rows. */
export function TrayRule() {
  return <div aria-hidden="true" className="mx-md h-(--size-hairline) shrink-0 bg-hairline" />;
}

/**
 * The agent's own sentence a question was asked in, shown on a rest over its
 * line: without its Markdown marks (`**`, `` ` ``, links, list markers:
 * `markdownPlainText`, beside `sentenceIn` in `markdownPlain.ts`), its
 * newlines folded into spaces. None for one kept before the sentence was.
 */
function asked(ask: AskLine): string | undefined {
  return markdownPlainText(ask.quote ?? "").replace(/\s*\n\s*/g, " ") || undefined;
}

/**
 * One question: the whole row goes to where it was asked, with its words, when
 * it was asked and `×` or, once put away, struck through with 되돌리기. Alone
 * it is led by `확인할 것`, as a head row is (`TrayLead`); in a list by its dot,
 * from the head's words' start (`GROUP_ROW`), the head above saying the rest. On the phone (`touch`) it stands in two floors
 * (operator, 2026-12-24): what it is, when it was asked and its presses over the question, which has the box's whole width and
 * up to three lines, since beside them it had a third of a phone's.
 */
function AskRow({ ask, inList, away, lit, gone, touch, fold, onGo, onAnswer, onAway, onBack }: {
  ask: AskLine;
  inList: boolean;
  away: boolean;
  lit: boolean;
  gone: boolean;
  /** The phone's row: two floors, its presses a finger's height. */
  touch: boolean;
  /** Opens the tray it keeps the one line of while that is folded (`FoldedAsk`); null while it stands whole. */
  fold: (() => void) | null;
  onGo: () => void;
  onAnswer: (() => void) | null;
  /** 무시하기; null where a question cannot be put away here, its end column held empty. */
  onAway: (() => void) | null;
  onBack: () => void;
}) {
  const { t } = useInterfaceTranslation();
  const said = ask.text;
  const dim = away || gone;
  if (touch) {
    return (
      <div className={cn("relative flex min-w-0 flex-col", lit && !fold && "bg-accent")} data-desk-thread-ask-row={ask.id} data-dismissed={away ? "true" : undefined} data-lit={lit ? "true" : undefined}>
        {fold ? <FoldedAsk said={said} more={0} away={away} onUnfold={fold} onAnswer={away ? null : onAnswer} data-desk-thread-ask-answer={ask.id} /> : (
          <>
            {dim ? null : <RowOverlayButton className="rounded-none" aria-label={t("desk.asks.go", { question: said })} onClick={onGo} data-desk-thread-ask={ask.id} />}
            <span className={cn("pointer-events-none relative flex min-h-(--size-touch-target) min-w-0 items-center gap-xs pl-md", TRAY_END_ROW)}>
              {inList ? <AskDot away={away} gone={gone} /> : <AskLead away={away} />}
              {away ? <span className="text-caption text-muted-foreground">{t("desk.asks.dismissed")}</span> : <AskedAgo at={ask.at_unix_ms} />}
              {gone && !away ? <span className="text-caption text-muted-foreground" data-desk-thread-ask-gone={ask.id}>{t("desk.asks.gone")}</span> : null}
              <span className="pointer-events-auto ml-auto flex shrink-0 items-center">
                {away ? <Button variant="text" size="inline" className={cn("px-xs text-body", TOUCH)} onClick={onBack} data-desk-thread-ask-undo={ask.id}>{t("backlog.panel.undo")}</Button> : null}
                {!away && onAnswer ? <Button variant="text" size="inline" className={cn("px-xs text-body", TOUCH)} onClick={onAnswer} data-desk-thread-ask-answer={ask.id}>{t("desk.asks.answer")}</Button> : null}
                {!away && onAway ? <DismissLine ask={ask} touch onAway={onAway} /> : null}
              </span>
            </span>
          </>
        )}
        <div className="pointer-events-none relative">
          <Unfold open={!fold}>
            <span className={cn("mb-md ml-md mr-lg min-w-0 break-keep text-subhead", gone ? "block whitespace-pre-wrap" : "line-clamp-3", away && "line-through", dim ? "text-muted-foreground" : "text-foreground")} data-desk-thread-ask-words={ask.id}>{said}</span>
          </Unfold>
        </div>
      </div>
    );
  }
  return (
    <div className={cn("relative flex min-w-0 items-start gap-xs", TRAY_END_ROW, inList ? cn(WORDS_START, "py-xs") : "py-sm pl-md", lit && "bg-accent")} data-desk-thread-ask-row={ask.id} data-dismissed={away ? "true" : undefined} data-lit={lit ? "true" : undefined}>
      {away || gone ? null : <RowOverlayButton className="rounded-none" aria-label={t("desk.asks.go", { question: said })} onClick={onGo} data-desk-thread-ask={ask.id} />}
      <span className="pointer-events-none relative flex min-w-0 flex-1 items-start gap-xs">
        {inList ? (
          <AskDot away={away} gone={gone} />
        ) : <AskLead away={away} then />}
        <span className={cn("min-w-0 flex-1", away ? "truncate line-through" : gone ? "whitespace-pre-wrap break-words" : "line-clamp-2", dim ? "text-muted-foreground" : "text-foreground")} title={asked(ask)} data-desk-thread-ask-words={ask.id}>{said}</span>
      </span>
      <span className="relative flex shrink-0 items-center gap-xxs">
        {away ? (
          <>
            <span className="px-xxs text-caption text-muted-foreground">{t("desk.asks.dismissed")}</span>
            <Button variant="text" size="inline" className="px-xxs text-caption" onClick={onBack} data-desk-thread-ask-undo={ask.id}>{t("backlog.panel.undo")}</Button>
          </>
        ) : (
          <>
            {gone ? <span className="px-xxs text-caption text-muted-foreground" data-desk-thread-ask-gone={ask.id}>{t("desk.asks.gone")}</span> : null}
            <AskedAgo at={ask.at_unix_ms} />
            {onAnswer ? <Button variant="text" size="inline" className="px-xxs text-caption" onClick={onAnswer} data-desk-thread-ask-answer={ask.id}>{t("desk.asks.answer")}</Button> : null}
            {onAway ? <DismissLine ask={ask} onAway={onAway} /> : <span aria-hidden="true" className={TRAY_END} data-tray-end="empty"><span className="size-(--size-icon-sm)" /></span>}
          </>
        )}
      </span>
    </div>
  );
}

/** A question's dot in the mark column, the phone's and the desktop's: a ring once the conversation no longer holds its message, grey once put away. */
function AskDot({ away, gone }: { away: boolean; gone: boolean }) {
  return <span aria-hidden="true" className="flex h-[1lh] w-(--size-agent-mark) shrink-0 items-center justify-center"><span className={cn("size-(--size-tab-status-dot) rounded-full", away ? "bg-muted-foreground" : gone ? "border border-open-ask" : "bg-open-ask")} data-desk-thread-ask-dot={gone && !away ? "ring" : "true"} /></span>;
}

/** What leads a lone question: the mark and `확인할 것`. */
function AskLead({ away, then = false }: { away: boolean; then?: boolean }) {
  const { t } = useInterfaceTranslation();
  return <TrayLead mark={<StatusMark mark="turn" read={away} />} lead={<span className={away ? "text-muted-foreground" : "text-open-ask"} data-desk-thread-ask-lead="true">{t("desk.ask.question")}</span>} then={then} />;
}

/** A question's `×`, 무시하기. */
function DismissLine({ ask, touch = false, onAway }: { ask: AskLine; touch?: boolean; onAway: () => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <Hint label={t("sessionWork.dismiss")}>
      <Button variant="row-action" size="icon-xs" className={cn(TRAY_END, touch && TOUCH)} aria-label={t("sessionWork.dismiss")} onClick={onAway} data-desk-thread-ask-dismiss={ask.id} data-tray-end="dismiss">
        <XIcon aria-hidden="true" />
      </Button>
    </Hint>
  );
}

/** When a question was asked: `20초 전`. */
export function AskedAgo({ at }: { at: number }) {
  const { t } = useInterfaceTranslation();
  const elapsed = useElapsed(at);
  return elapsed === null ? null : <span className="shrink-0 px-xxs text-caption whitespace-nowrap text-muted-foreground" data-desk-thread-ask-ago="true">{t("desk.asks.ago", { time: elapsed })}</span>;
}

/**
 * How every line of the tray starts, a head row (`TrayHead`) and a lone question's row (`AskRow`) alike: its mark in the
 * mark column, centred on the first line, its lead, then what leads the words after it (`then`): `·`, or the words'
 * own mark (a lone running session's agent logo).
 */
function TrayLead({ mark, lead, then }: { mark: ReactNode; lead: ReactNode; then: ReactNode }) {
  return (
    <>
      <span aria-hidden="true" className="flex h-[1lh] shrink-0 items-center">{mark}</span>
      <span className="shrink-0">{lead}</span>
      {then === true ? <span aria-hidden="true" className="shrink-0 text-muted-foreground">·</span> : then === false ? null : then}
    </>
  );
}

/**
 * One line of the tray, the same row folded and unfolded (Doop page `볼 것 더 잘 보이게 (12-07)`, candidate B, frame ⑤):
 * its mark in the mark column, its lead (`확인할 것 N`, `볼 것 n`, `도는 중`) in the body's regular weight, its colour
 * alone telling the kinds apart, `·` (or `wordsMark`) and the words after it, what stands at its right (`meta`) and the
 * chevron, which alone turns, ⌄ folded and ⌃ unfolded, in the tray's end column (`TRAY_END`); a press anywhere on it
 * folds and unfolds. `open` null is a kind's one item as its own row (one-regular.html, operator 2026-12-07): no
 * chevron but `end` (a View's `↗`) or the column held empty, and a press (`onPress`) acts on that item at once, or,
 * with none, nothing; `under` is a second line under its words, still the row's. `action` is a control of its own
 * before the chevron (`모두 치우기`), over a row that still folds wherever else it is pressed.
 */
export function TrayHead({ open, onPress, mark, lead, words = null, wordsMark = null, meta = null, action = null, end = null, under = null, lit = false, label, className, ...rest }: {
  open: boolean | null;
  onPress: (() => void) | null;
  mark: ReactNode;
  lead: ReactNode;
  words?: ReactNode;
  /** What leads the words in place of `·`, such as a session's agent logo. */
  wordsMark?: ReactNode;
  meta?: ReactNode;
  /** A control in the row, with the row's own name: its press lies behind the words and cannot take its name from them. */
  action?: { control: ReactNode; rowName: string } | null;
  /** What stands in the end column of a row with nothing to fold, such as a View's `↗`. */
  end?: ReactNode;
  under?: ReactNode;
  lit?: boolean;
  /** The press's name, where the row's own words do not say what it does. */
  label?: string;
  className?: string;
} & Record<`data-${string}`, string | number | undefined>) {
  const Chevron = open ? ChevronUpIcon : ChevronDownIcon;
  const line = (
    <>
      <TrayLead mark={mark} lead={lead} then={wordsMark ?? words !== null} />
      {words === null ? <span className="flex-1" /> : <span className="min-w-0 flex-1 truncate" data-tray-head-words="true">{words}</span>}
      {meta}
      {action ? <span className="pointer-events-auto flex shrink-0 items-center">{action.control}</span> : null}
      <span aria-hidden="true" className={TRAY_END} data-tray-end={open === null ? (end === null ? "empty" : "end") : "chevron"}>
        {open === null ? end ?? <span className="size-(--size-icon-sm)" /> : <Chevron className="size-(--size-icon-sm) text-muted-foreground" />}
      </span>
    </>
  );
  const marks = { "data-tray-head": open === null ? "fixed" : open ? "open" : "folded", "data-lit": lit ? "true" : undefined, ...rest };
  const body = under === null ? line : (
    <span className="flex min-w-0 flex-1 flex-col">
      <span className="flex min-w-0 items-center gap-xs">{line}</span>
      <span className="flex min-w-0 gap-xs"><span aria-hidden="true" className="w-(--size-agent-mark) shrink-0" />{under}</span>
    </span>
  );
  const look = cn("gap-xs px-md py-sm", TRAY_END_ROW, lit && "bg-accent", className);
  if (!onPress) return <div className={cn("flex min-w-0 items-center", look)} {...marks}>{body}</div>;
  if (action) {
    return (
      <div className={cn("relative flex min-w-0 items-center", look)}>
        <RowOverlayButton className="rounded-none" aria-expanded={open ?? undefined} aria-label={action.rowName} onClick={onPress} {...marks} />
        <span className="pointer-events-none relative flex min-w-0 flex-1 items-center gap-xs">{body}</span>
      </div>
    );
  }
  return (
    <RowButton className={cn("rounded-none", look)} aria-expanded={open ?? undefined} aria-label={label} onClick={onPress} {...marks}>
      {body}
    </RowButton>
  );
}

// A View's row is one line; the list is about four rows tall and scrolls past that.
const VIEWS_HEIGHT = "max-h-[calc((1lh+var(--spacing-xs)*2)*4)]";

/**
 * The Views not looked at yet, in the tray between the questions and the running work (Doop page `볼 것 더 잘 보이게
 * (12-07)`, candidate B, frames ⑤ ⑥): one View is its own row, the foreground dot, `볼 것 · <name>` and `↗`, a press
 * opening it; several are one head row, `볼 것 n · <newest> 외 n`, unfolding the `뷰 N` chip's own rows under it from
 * its words' start (`ViewRow`), each opening its View as there. A View leaves the line once it is looked at, the line
 * going with the last. Esc folds it.
 */
function ViewsTray({ toLook, fold, kept }: TrayViews & { fold: BoxFold | undefined; kept: KeptLine | null }) {
  const { t } = useInterfaceTranslation();
  const several = toLook.length > 1;
  const [open, toggle] = useTrayFold(several);
  const newest = toLook[0];
  if (!newest) throw new Error("ViewsTray drawn with no View to look at");
  const columns = viewColumns(toLook);
  const lead = (words: string) => <span className="text-foreground">{words}</span>;
  const shows = open && !kept;
  return (
    <div className="flex min-w-0 flex-col" data-tray-views={toLook.length} data-tray-views-open={shows ? "true" : "false"}>
      {several ? (
        <TrayHead
          open={shows}
          onPress={kept ? () => { kept.onUnfold(); if (!open) toggle(); } : toggle}
          mark={<StatusMark mark="look" />}
          lead={lead(t("desk.views.toLook", { count: toLook.length }))}
          words={`${newest.label} ${t("agents.line.lookOthers", { count: toLook.length - 1 })}`}
          data-tray-views-head="true"
        />
      ) : (
        <TrayHead
          open={kept && !kept.alone ? false : null}
          onPress={kept && !kept.alone ? kept.onUnfold : newest.open}
          mark={<StatusMark mark="look" />}
          lead={lead(t("agents.mark.look"))}
          words={newest.label}
          end={<ArrowUpRightIcon className="size-(--size-icon-sm) text-muted-foreground" />}
          data-tray-views-head="true"
          data-desk-view-row={newest.id}
        />
      )}
      {open ? (
        <Folding fold={fold}>
          <ol className={cn("min-w-0 overflow-y-auto", columns.grid, VIEWS_HEIGHT)} data-tray-views-list={toLook.length}>
            {toLook.map((line) => <li key={line.id} className="col-span-full grid grid-cols-subgrid"><ViewRow line={line} columns={columns} place="tray" className={GROUP_ROW} /></li>)}
          </ol>
        </Folding>
      ) : null}
    </div>
  );
}

/**
 * What a session still runs, handed to the tray (`ThreadAsks`' `running`): the work in the one web shape
 * (`RunningWork`, `runningWork` makes it from a session's row), a press on a session's row (`onOpen`, opening it as
 * its chip does) and on any other (`onGo`, to where it started, when `canGo` lets it), and the row gone to now.
 */
export type TrayRunning<C extends RunningChild = AgentRow> = {
  work: RunningWork<C>;
  onGo: (item: RunningItem<C>) => void;
  onOpen: (item: RunningItem<C>) => void;
  /** Whether a row's start can be gone to (its place found, or not known until the pages before are read). */
  canGo: (item: RunningItem<C>) => boolean;
  lit?: string | null;
  /** How the screen draws a running session it names: Desk's and a pane's from the snapshot's row (`ROW_FACE`), the phone's from its own. */
  face: SessionFace<C>;
};

/**
 * How a screen draws a session the tray names as running, with its own row part: its name, its agent's mark, the grey line of
 * what it does now (`detail`, null for none), its whole row in the unfolded list (`row`), and the session a press opens (`ref`).
 */
export type SessionFace<C> = {
  name: (child: C) => string;
  logo: (child: C) => ReactNode;
  detail: (t: ReturnType<typeof useInterfaceTranslation>["t"], child: C) => ReactNode;
  row: (child: C) => ReactNode;
  ref: (child: C) => DeskSessionRef;
};

// A session's row stands about two of the sidebar's lines tall, a subagent's one; the list is about four rows tall and scrolls past that.
const RUNNING_HEIGHT = "max-h-[calc(var(--size-sidebar-line)*7)]";

/**
 * What a session still runs, in the tray under its questions (Doop page `입력칸 위 · 도는 서브에이전트·백그라운드`,
 * candidate A, frames ② ③ ⑥ ⑦): one piece of work is its own row (`RunningOne`); more are, folded, one line of the
 * breathing working dot, `도는 중`, `세션 n · 서브에이전트 n · 백그라운드 n` (a kind with none left out), how long the
 * oldest has run and `⌄`, its head row (`TrayHead`); unfolded, that same row, its chevron turned, over the rows in the
 * sidebar's own shapes (`RunningRow`) from its words' start, the sessions it started first, then
 * the subagents and then the background jobs, each kind oldest first, as one block of lines, in a list
 * about four rows tall that scrolls inside, so the box below never moves; Esc folds it. The ones the core counts but
 * does not name close the list as `외 N개`.
 */
function RunningTray<C extends RunningChild>({ work, onGo, onOpen, canGo, lit = null, face, fold, kept }: TrayRunning<C> & { fold: BoxFold | undefined; kept: KeptLine | null }) {
  const { t } = useInterfaceTranslation();
  const several = work.sessions + work.subagents + work.background > 1;
  const [open, toggle] = useTrayFold(several);
  const counts = [
    work.sessions > 0 ? t("desk.running.sessions", { count: work.sessions }) : null,
    work.subagents > 0 ? t("desk.running.subagents", { count: work.subagents }) : null,
    work.background > 0 ? t("desk.running.background", { count: work.background }) : null,
  ].filter((part): part is string => part !== null).join(" · ");
  const named = (kind: RunningItem<C>["kind"]) => work.items.filter((item) => item.kind === kind).length;
  const unnamed = { session: Math.max(0, work.sessions - named("session")), subagent: Math.max(0, work.subagents - named("subagent")), background: Math.max(0, work.background - named("background")) };
  const shows = open && !kept;
  const marks = { "data-running-tray": !several ? "one" : shows ? "open" : "folded", "data-running-sessions": work.sessions, "data-running-subagents": work.subagents, "data-running-background": work.background };
  // One piece of work is its own row; one the core counts and does not name is its count alone, with nothing to unfold.
  const only = several ? undefined : work.items[0];
  if (only) return <RunningOne item={only} face={face} since={work.since} lit={lit === only.id} onPress={runningPress(only, { onGo, onOpen, canGo })} kept={kept} />;
  const head = (folded: boolean) => (
    <TrayHead
      open={several ? shows : kept && !kept.alone ? false : null}
      onPress={kept && (several || !kept.alone) ? () => { kept.onUnfold(); if (several && !open) toggle(); } : several ? toggle : null}
      mark={<StatusMark mark="going" />}
      lead={<span className="text-muted-foreground">{t("desk.running.lead")}</span>}
      words={<span className="text-muted-foreground" data-running-counts="true">{counts}</span>}
      meta={<RunFor since={work.since} />}
      data-running-head="true"
      {...(folded ? marks : {})}
    />
  );
  if (!open) return head(true);
  const row = (item: RunningItem<C>) => <RunningRow item={item} face={face} lit={lit === item.id} onPress={runningPress(item, { onGo, onOpen, canGo })} />;
  // Each kind's rows, then the line for the ones it counts but does not name, so `외 N개` stays with its own kind.
  const kindRows = (kind: RunningItem<C>["kind"]) => work.items.filter((item) => item.kind === kind).map((item) => ({ key: item.id, more: null, node: row(item) }));
  const moreRow = (kind: RunningItem<C>["kind"], node: ReactNode) => (unnamed[kind] > 0 ? [{ key: `more:${kind}`, more: kind, node }] : []);
  const sessions = [
    ...kindRows("session"),
    ...moreRow("session", <SubagentLine row={{ id: "more:session", task: t("desk.running.more", { count: unnamed.session }) }} mark={<StatusMark mark="going" />} className={GROUP_ROW} />),
  ];
  const lines = [
    ...kindRows("subagent"),
    ...moreRow("subagent", <SubagentMoreLine count={unnamed.subagent} listed={named("subagent")} className={GROUP_ROW} />),
    ...kindRows("background"),
    ...moreRow("background", <SubagentLine row={{ id: "more:background", task: t("desk.running.more", { count: unnamed.background }) }} mark={<BackgroundMark />} className={GROUP_ROW} />),
  ];
  return (
    <div className="flex min-w-0 flex-col" {...marks}>
      {head(false)}
      <Folding fold={fold}>
        <ol className={cn("min-w-0 overflow-y-auto", RUNNING_HEIGHT)} data-running-list={work.items.length}>
          {sessions.map((one) => <li key={one.key} className="min-w-0" data-running-more={one.more ?? undefined}>{one.node}</li>)}
          {lines.length > 0 ? (
            <li className="min-w-0">
              <ol className="min-w-0">
                {lines.map((one) => <li key={one.key} className="min-w-0" data-running-more={one.more ?? undefined}>{one.node}</li>)}
              </ol>
            </li>
          ) : null}
        </ol>
      </Folding>
    </div>
  );
}

/** What a running row says, and the name of its press: a session opens, the rest are gone to. */
function runningWords<C extends RunningChild>(t: ReturnType<typeof useInterfaceTranslation>["t"], item: RunningItem<C>, face: SessionFace<C>): { said: string; label: string } {
  const said = item.kind === "session" ? face.name(item.child) : subagentWords(t, item.subagent);
  return { said, label: t(item.kind === "session" ? "desk.running.open" : "desk.running.go", { work: said }) };
}

/** What a press on a running row does: a session opens, the rest go to where they started, when that can be found. */
function runningPress<C extends RunningChild>(item: RunningItem<C>, { onGo, onOpen, canGo }: Pick<TrayRunning<C>, "onGo" | "onOpen" | "canGo">): (() => void) | null {
  return item.kind === "session" ? () => onOpen(item) : canGo(item) ? () => onGo(item) : null;
}

/**
 * The one piece of work a session runs, as its own row (one-regular.html ①, operator 2026-12-07): the working dot,
 * `도는 중`, a session's agent logo and title with the grey line of what it does now under it (`sessionDetail`),
 * `서브에이전트 ·` and what it was asked, or a background job's words, and how long it has run; a press does what its row's press does in the list.
 */
function RunningOne<C extends RunningChild>({ item, face, since, lit, onPress, kept }: { item: RunningItem<C>; face: SessionFace<C>; since: number | null; lit: boolean; onPress: (() => void) | null; kept: KeptLine | null }) {
  const { t } = useInterfaceTranslation();
  const logos = useAgentLogosShown();
  const session = item.kind === "session" ? item.child : null;
  const words = runningWords(t, item, face);
  const { label } = words;
  // A lone subagent says that it is one, so it never reads as a session (operator 2026-12-26).
  const said = item.kind === "subagent" ? [t("conversation.background.subagent"), item.subagent.task ?? item.subagent.kind].filter(Boolean).join(" · ") : words.said;
  const under = session ? face.detail(t, session) : null;
  // Folded with the tray it is one line, whose press opens the rest of it.
  const folds = kept !== null && (!kept.alone || under !== null);
  return (
    <TrayHead
      open={folds ? false : null}
      onPress={folds ? kept.onUnfold : onPress}
      lit={lit}
      label={folds ? said : label}
      mark={<StatusMark mark="going" />}
      lead={<span className="text-muted-foreground">{t("desk.running.lead")}</span>}
      wordsMark={session && logos ? face.logo(session) : null}
      words={<span className={cn(session ? "text-foreground" : "text-muted-foreground", item.kind === "background" && "font-mono")} title={said}>{said}</span>}
      meta={<RunFor since={since} />}
      under={folds ? null : under}
      data-running-tray="one"
      data-running-head="true"
      data-running-row={item.id}
      data-running-kind={item.kind}
    />
  );
}

/** A background job's mark in the mark column: the shell prompt, as small as a subagent's dot stands. */
function BackgroundMark() {
  return (
    <span aria-hidden="true" data-running-mark="background" className="inline-flex size-(--size-agent-mark) shrink-0 items-center justify-center text-muted-foreground">
      <TerminalIcon className="size-full" />
    </span>
  );
}

/**
 * One running piece of work in the sidebar's own shape: a session as its sidebar row draws it (status mark, agent
 * mark, title and time, then the line the sidebar gives it, such as `답장 1개 기다림`), a subagent as the sidebar
 * lists it under its agent, its words starting where a session's agent mark stands, a background job in that same
 * line with its command as the task. A press opens a session, or goes to where the rest started, when it can; the
 * rows press, so a subagent's line is not dimmed here as it is under a sidebar row, where it has nothing to press.
 */
function RunningRow<C extends RunningChild>({ item, face, lit, onPress }: { item: RunningItem<C>; face: SessionFace<C>; lit: boolean; onPress: (() => void) | null }) {
  const { t } = useInterfaceTranslation();
  const body = item.kind === "session" ? face.row(item.child)
    : <SubagentLine row={item.subagent} mark={item.kind === "background" ? <BackgroundMark /> : undefined} code={item.kind === "background"} className="min-w-0 flex-1 opacity-100" />;
  const { label } = runningWords(t, item, face);
  const marks = { "data-running-row": item.id, "data-running-kind": item.kind, "data-lit": lit ? "true" : undefined };
  return onPress ? (
    <RowButton className={cn("rounded-none py-0", WORDS_START, "pr-md", lit && "bg-accent")} aria-label={label} onClick={onPress} {...marks}>
      {body}
    </RowButton>
  ) : (
    <div className={cn("flex min-w-0", WORDS_START, "pr-md", lit && "bg-accent")} {...marks}>{body}</div>
  );
}

/**
 * A child session's row as the sidebar draws it in the project tree, where the rows above already say the project.
 * The tray lists a session only while it works, so where the sidebar gives it no line its second line is what it does
 * now in the row's grey, the row's `detail` that its Desk card reads as `now`; with none, the row is the title alone.
 */
function SessionLine({ child }: { child: AgentRow }) {
  const { t } = useInterfaceTranslation();
  return (
    <SessionRowBody
      mark={<>
        <StatusMark mark={child.mark} human={child.human_turn !== undefined} className={markTone(child)} />
        <AgentRowMark kind={child.agent_kind} bot={botStarter(child)} profile={child.profile} />
      </>}
      markHidden
      head={<>
        <AgentRecordTitle agent={child} className={child.state.title_emphasized ? "text-foreground" : "text-subtle-foreground"} />
        <Elapsed since={child.last_prompt_at_unix_ms} aria-hidden="true" className="shrink-0 font-mono text-caption text-muted-foreground" />
      </>}
      detail={sessionDetail(t, child)}
    />
  );
}

/**
 * A running session's second line: the line the sidebar gives it, else what it does now in the row's grey, else none
 * (null, so its row draws no second line).
 */
function sessionDetail(t: ReturnType<typeof useInterfaceTranslation>["t"], child: AgentRow): ReactNode {
  const line = detailLine(child, sidebarLine(child, { lookChip: true }));
  if (line) return <RowLineText aria-hidden="true" parts={lineParts(t, child, line)} className={cn("flex-1", lineTone(line, child))} />;
  const now = ownSentence(child);
  return now ? <RowLineText aria-hidden="true" parts={{ lead: null, text: now, tail: null }} className={cn("flex-1", QUIET_LINE_TONE)} data-running-now="true" /> : null;
}

/** How long the oldest has run: `5분째`. */
function RunFor({ since }: { since: number | null }) {
  const { t } = useInterfaceTranslation();
  const elapsed = useElapsed(since);
  return elapsed === null ? null : <span className="shrink-0 text-caption text-muted-foreground" data-running-for="true">{t("desk.running.for", { time: elapsed })}</span>;
}

/** How Desk and a pane's conversation draw a running session: from the snapshot's row, as the sidebar draws it. */
export const ROW_FACE: SessionFace<AgentRow> = {
  name: (child) => child.identity_label,
  logo: (child) => <AgentRowMark kind={child.agent_kind} bot={botStarter(child)} profile={child.profile} />,
  detail: sessionDetail,
  row: (child) => <SessionLine child={child} />,
  ref: (child) => ({ name: child.identity_label, mark: child.mark, agent_kind: child.agent_kind, pane_id: child.pane_id }),
};
