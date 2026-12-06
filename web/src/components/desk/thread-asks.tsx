import { ChevronDownIcon, ChevronUpIcon, XIcon } from "lucide-react";
import { useState, type ReactNode } from "react";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import { markdownPlainText } from "../../markdownPlain";
import { useElapsed } from "../elapsed";
import { useAwayAsks, type AskLine } from "../open-asks";
import { Button } from "../ui/button";
import { useEscapeLayer } from "../ui/layer";
import { RowButton, RowOverlayButton } from "../ui/row-button";
import { Hint } from "../ui/tooltip";

const NO_GONE: ReadonlySet<string> = new Set();

// One row is two lines of the question at most, with room above and below;
// the list is three rows tall, its hairlines included, and scrolls past that.
const LIST_HEIGHT = "max-h-[calc((2lh+var(--spacing-sm)*2)*3+var(--size-hairline)*2)]";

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
 * while this session stays open (`useAwayAsks`). Several fold to `확인할 것 N ·
 * first question ⌄` and unfold under a head of `확인할 것 N` and `접기 ⌃`, one row
 * each in a list three rows tall that scrolls inside, so the input box below
 * never moves for it; Esc folds it again. A Hide Bot thread's (`headed`) always stands
 * under that head, its question below with its dot (final.html ④, operator 2026-12-06),
 * the head with no fold while it holds one question. `running` is what the session still runs (`RunningTray`), which
 * shares the tray: under the questions past a hairline (frame ⑥ of the page `입력칸 위 · 도는 서브에이전트·백그라운드`),
 * or alone, the tray standing while either has something to say.
 */
export function ThreadAsks({ asks, onGo, onSet, lit = null, gone = NO_GONE, headed = false, running = null }: {
  asks: readonly AskLine[];
  onGo: (ask: AskLine) => void;
  onSet: (id: string, status: "open" | "dismissed") => void;
  lit?: string | null;
  /** The questions whose message the conversation no longer holds (`askPlace`). */
  gone?: ReadonlySet<string>;
  /** Draw the head `확인할 것 N` over the questions even for one (a Hide Bot thread's tray, final.html ④). */
  headed?: boolean;
  /** What the session still runs, drawn under the questions in the same tray (`RunningTray`); null when nothing runs. */
  running?: ReactNode;
}) {
  const { t } = useInterfaceTranslation();
  const { lines, isAway, putAway, bringBack } = useAwayAsks(asks, onSet);
  const [listOpen, setListOpen] = useState(false);
  // While the list is unfolded, Esc folds it first, before it reaches what is under it (■'s stop beside Hide Bot).
  useEscapeLayer(listOpen && lines.length > 1, () => setListOpen(false));
  const first = lines[0];
  if (!first && !running) return null;
  const open = lines.filter((ask) => !isAway(ask.id));
  const several = lines.length > 1;
  const row = (ask: AskLine, inList: boolean) => (
    <AskRow
      ask={ask}
      inList={inList}
      away={isAway(ask.id)}
      lit={lit === ask.id}
      gone={gone.has(ask.id)}
      onGo={() => onGo(ask)}
      onAway={() => putAway(ask)}
      onBack={() => bringBack(ask.id)}
    />
  );
  return (
    <div className="shrink-0 -mb-md">
      <div
        className="flex min-w-0 flex-col overflow-hidden rounded-t-lg border border-b-0 border-hairline bg-code-block pb-md text-body"
        data-desk-thread-asks={open.length}
        data-desk-thread-asks-open={several ? (listOpen ? "true" : "false") : undefined}
      >
        {!first ? null : !several && !headed ? (
          row(first, false)
        ) : listOpen || !several ? (
          <>
            <div className="flex min-h-(--size-control-compact) min-w-0 items-center gap-xs pl-md pr-xs">
              <span className={cn("min-w-0 flex-1 font-semibold", open.length > 0 ? "text-open-ask" : "text-muted-foreground")} data-desk-thread-ask-lead="true">{open.length > 0 ? t("desk.asks.count", { count: open.length }) : t("desk.ask.question")}</span>
              {several ? <FoldButton open onClick={() => setListOpen(false)} label={t("paneTurn.fold")} data-desk-thread-asks-fold="true" /> : null}
            </div>
            <ol className={cn("min-w-0 overflow-y-auto", LIST_HEIGHT)} data-desk-thread-asks-list={lines.length}>
              {lines.map((ask) => <li key={ask.id} className="min-w-0 border-t border-hairline first:border-t-0">{row(ask, true)}</li>)}
            </ol>
          </>
        ) : (
          <RowButton className="gap-xs rounded-none px-md py-sm" aria-expanded={false} onClick={() => setListOpen(true)} data-desk-thread-asks-more={lines.length - 1}>
            <span className="shrink-0 font-semibold text-open-ask" data-desk-thread-ask-lead="true">{t("desk.asks.count", { count: open.length })} ·</span>
            <span className={cn("min-w-0 flex-1 truncate", (isAway(first.id) || gone.has(first.id)) && "text-muted-foreground", isAway(first.id) && "line-through")} title={asked(first)}>{first.text}</span>
            <ChevronDownIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-muted-foreground" />
          </RowButton>
        )}
        {first && running ? <TrayRule /> : null}
        {running}
      </div>
    </div>
  );
}

/** The hairline between the tray's parts, inset to the words' edges (frames ③ and ⑥). */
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
 * it is led by `확인할 것`; in a list by its dot, the head above saying the rest.
 */
function AskRow({ ask, inList, away, lit, gone, onGo, onAway, onBack }: {
  ask: AskLine;
  inList: boolean;
  away: boolean;
  lit: boolean;
  gone: boolean;
  onGo: () => void;
  onAway: () => void;
  onBack: () => void;
}) {
  const { t } = useInterfaceTranslation();
  const said = ask.text;
  const dim = away || gone;
  return (
    <div className={cn("relative flex min-w-0 items-start gap-xs py-sm pl-md pr-xs", lit && "bg-accent")} data-desk-thread-ask-row={ask.id} data-dismissed={away ? "true" : undefined} data-lit={lit ? "true" : undefined}>
      {away || gone ? null : <RowOverlayButton className="rounded-none" aria-label={t("desk.asks.go", { question: said })} onClick={onGo} data-desk-thread-ask={ask.id} />}
      <span className="pointer-events-none relative flex min-w-0 flex-1 items-start gap-xs">
        {inList ? (
          <span aria-hidden="true" className="flex h-[1lh] shrink-0 items-center"><span className={cn("size-(--size-tab-status-dot) rounded-full", away ? "bg-muted-foreground" : gone ? "border border-open-ask" : "bg-open-ask")} data-desk-thread-ask-dot={gone && !away ? "ring" : "true"} /></span>
        ) : (
          <span className={cn("shrink-0 font-semibold", away ? "text-muted-foreground" : "text-open-ask")} data-desk-thread-ask-lead="true">{t("desk.ask.question")}</span>
        )}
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
            <Hint label={t("sessionWork.dismiss")}>
              <Button variant="row-action" size="icon-xs" aria-label={t("sessionWork.dismiss")} onClick={onAway} data-desk-thread-ask-dismiss={ask.id}>
                <XIcon aria-hidden="true" />
              </Button>
            </Hint>
          </>
        )}
      </span>
    </div>
  );
}

/** When a question was asked: `20초 전`. */
function AskedAgo({ at }: { at: number }) {
  const { t } = useInterfaceTranslation();
  const elapsed = useElapsed(at);
  return elapsed === null ? null : <span className="px-xxs text-caption text-muted-foreground" data-desk-thread-ask-ago="true">{t("desk.asks.ago", { time: elapsed })}</span>;
}

/** A word that folds the list, with its chevron. */
export function FoldButton({ open, label, onClick, ...rest }: { open: boolean; label: string; onClick: () => void } & Record<`data-${string}`, string | number | undefined>) {
  return (
    <Button variant="text" size="inline" className="shrink-0 gap-xxs px-xxs text-caption text-subtle-foreground" aria-expanded={open} onClick={onClick} {...rest}>
      {label}
      {open ? <ChevronUpIcon aria-hidden="true" className="size-(--size-icon-sm)" /> : <ChevronDownIcon aria-hidden="true" className="size-(--size-icon-sm)" />}
    </Button>
  );
}
