// Hide Bot's center list (PRD hide-bot-threads D-02, D-11, D-16, D-30, D-31,
// B5-B10, B24, B46, B52; Doop page `가독성 (Slack처럼) 12-03`, RoomPost,
// ReplyBar and FeedDivider): one post per thread, oldest first as they were
// posted, each with my face, `나` and when, the words and the files it
// carried, then its reply bar: the bot's face with the status and agent,
// the reply count, the last reply's time and Hide AI's line about it.
// Posts minutes apart group, a day's caption heads its first post, and a post
// with a reply or a question not read yet stands on a faint wash. The rows are the core's
// (`desk_threads`); a press on the reply bar alone opens the thread at the
// right, so the row's words stay there to select and copy.

import { ChevronDownIcon, ChevronRightIcon, ChevronUpIcon, FolderIcon } from "lucide-react";
import { Fragment, memo, useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { sameData, useSteady } from "../../steady";
import { BotFace, BotFaceWithDot, type DeskBotFaceOf } from "../bot-mark";
import { EntryContextMenu } from "../entry-menu";
import { ThreadMark } from "./thread-mark";
import { formatDateTime } from "../../i18n/format";
import { useInterfaceTranslation } from "../../i18n/client";
import { requireInterfaceLanguage } from "../../i18n/locale";
import { THREAD_STATE, groupsWith, previewText, sameDay, threadStateWord, threadWash, writerOf } from "../../deskThreads";
import type { DeskJob, DeskThreadProject, DeskThreadRow, SessionPull } from "../../snapshot";
import { rowProjectNames } from "../../deskBots";
import { cn } from "../../lib/utils";
import { PicturePreview } from "../conversation/image-preview";
import { RuleLine } from "../conversation/rule-line";
import { Button } from "../ui/button";
import { RowOverlayButton, RowOverlayPress } from "../ui/row-button";
import { AuthorFace, AuthorName } from "./post-author";
import { threadRowMenu, type ThreadRowAction } from "./thread-row-menu";
import { Hint } from "../ui/tooltip";
import { FoundWords, SentFiles } from "./desk-chat";
import { QuoteBlock } from "./post-menu";
import { splitQuote } from "../../deskQuote";
import { bringToMiddle } from "../conversation/bring-to-middle";
import { AgoWords, ThreadClock } from "./thread-clock";
import { useOverflowing } from "./useOverflowing";
import { callDeskThreads } from "../../deskThreadCall";
import { useShellStore } from "../../store";
import { threadTurnLine } from "../../desk";
import { WorkingLine } from "./working-line";
import { ThreadChildWork, type ChildWorkActions, type RowPulls } from "./thread-child-work";
import { AgentPrMark } from "../pr-mark";

/** The face a room with no bot named stands its replies under: the default bot's, Hide's. */
const HIDE_FACE: DeskBotFaceOf = { default: true, name: "", look: null, photo: null };

/**
 * One post of a room (Doop page `가독성 (Slack처럼) 12-03`, RoomPost): the operator's face, `나` and the time, the post
 * whole up to six lines (bold while a reply is unread) and its files, then its reply bar, the one part whose press opens
 * its thread at the right (operator 2026-12-04: the words are there to drag over and copy), and `selected` is the thread open there (the fill and the primary edge). A post `grouped` with
 * the one before it, under five minutes on, drops its face and head and shows its time in the face's column on hover.
 * The thread's one mark is the bar's front dot, the core's, read as a sidebar session row's (operator 2026-12-06): my turn
 * orange and dimmed once read, a finished reply unread green, the bot at work grey; an unread reply also bolds the post.
 * My post never dims. A post whose dot is a finished reply not read stands on a faint green wash, one whose question is
 * not read on a faint yellow (`threadWash`; with-hide/hide issue 3819, operator 2026-12-10), laid over the pointer's
 * fill, never on the open thread's post, which keeps the selection's fill and edge.
 */
export function DeskThreadRowView({ row, selected, jobs, bot = null, places = NO_NAMES, grouped = false, cancelFailed = false, found = null, size = "desktop", child = null, pulls = null, onOpen, onCancel, onFilter }: {
  row: DeskThreadRow;
  /** The phone's room: its reply bar a finger's height (DESIGN_GUIDE, The phone). */
  size?: ListSize;
  selected: boolean;
  jobs: Readonly<Record<string, DeskJob>>;
  /** The room's bot, whose face stands at its reply bar (PRD Hide Bot 2 B6); Hide's when null. */
  bot?: DeskBotFaceOf | null;
  /** What its bar names of the projects it worked in (`rowProjectNames`, drawing ⑫). */
  places?: RowNames;
  grouped?: boolean;
  cancelFailed?: boolean;
  /** A find's term while the find shows this post: lit in its words. */
  found?: string | null;
  /**
   * Where the lines under its bar press to for its thread, which draw what its missions and sessions do now
   * (`ThreadChildWork`); null where none is drawn (the phone, which the Mac sends no `child_work`).
   */
  child?: ((thread: number) => ChildWorkActions) | null;
  /** Where the bar reads the thread's pull requests, drawn at its right end, and what a press opens; null draws none. */
  pulls?: RowPulls | null;
  onOpen: () => void;
  onCancel?: () => void;
  /** A press on the project at the bar's right end: the room shows that project's threads (B11). */
  onFilter?: (project: string) => void;
}) {
  const { t } = useInterfaceTranslation();
  const shownFiles = row.attachments.length;
  // An automation's or a connection's post stands under its name with its chip, never as the operator's (PRD
  // bot-automation B9, external-connections B11).
  const author = row.opener;
  const wash = selected ? null : threadWash(row);
  return (
    <div
      className={cn("group/thread relative grid grid-cols-[var(--size-control)_1fr] gap-md px-xl pb-md", grouped ? "pt-none" : "pt-md", selected ? "bg-selected shadow-[inset_var(--size-selected-edge)_0_0_var(--primary)]" : cn(wash, "hover:bg-accent"))}
      data-desk-thread-row={row.number}
      // The room's place, kept by its foot (`useConversationFoot`) while a thread or another bot is open, is this row.
      data-scroll-anchor={`t${row.number}`}
      data-desk-thread-grouped={grouped ? "true" : undefined}
      data-desk-thread-selected={selected ? "true" : undefined}
      data-desk-thread-unread={row.unread ? "true" : undefined}
      data-desk-thread-wash={wash ?? undefined}
      data-desk-found={found !== null || undefined}
    >
      {grouped ? (
        <span aria-hidden="true" className="flex h-[calc(var(--text-subhead)*1.6)] items-center justify-end opacity-0 group-hover/thread:opacity-100"><ThreadClock at={row.at_unix_ms} className="tracking-tight" /></span>
      ) : <AuthorFace author={author} />}
      <div className="flex min-w-0 flex-col">
        {grouped ? null : (
          <div className="flex items-baseline gap-sm">
            <b className="min-w-0 truncate text-body font-semibold text-foreground" data-desk-thread-author={author?.kind ?? "operator"} data-desk-thread-automation={author?.kind === "automation" ? author.id : undefined}><AuthorName author={author} /></b>
            <ThreadClock at={row.at_unix_ms} />
          </div>
        )}
        {row.text ? <RowPost thread={row.number} text={row.text} cut={row.text_cut} unread={row.unread} found={found} /> : null}
        {shownFiles > 0 ? (
          <div className="mt-xs self-start" data-desk-thread-files={row.files}>
            <SentFiles attachments={row.attachments} small row more={row.files - shownFiles} />
          </div>
        ) : row.files > 0 ? <p className="mt-xxs text-caption text-muted-foreground" data-desk-thread-files={row.files}>{t("desk.list.files", { count: row.files })}</p> : null}
        <ReplyBar row={row} places={places} jobs={jobs} bot={bot ?? HIDE_FACE} selected={selected} cancelFailed={cancelFailed} size={size} child={child} pulls={pulls} onOpen={onOpen} onCancel={onCancel} onFilter={onFilter} />
      </div>
    </div>
  );
}

/**
 * A post's reply bar (Doop ReplyBar): the thread's one status mark at its front, the core's, as a sidebar row draws it
 * (`ThreadMark`; its bot at work grey and breathing, the operator's turn orange and a read one dimmed, a wait or a
 * session at work still, a finished reply not read green, a stopped or cut one not read the white dot, the faint ring at rest; operator 2026-12-05 and 2026-12-06,
 * final.html 3), then the bot's face with the thread's agent's logo at its lower-right corner, at rest and while a turn
 * runs alike (operator 2026-12-07, mission-135), and while its turn runs the conversation's working line beside it (`불러오는 중`,
 * `대기 n번째`, `생각 중`, `명령 실행 중` and the time from the send, `WorkingLine`) in place of what follows (operator
 * 2026-12-05, mission-132); at rest, `답글 n` in bold, a seat's
 * wait in its words `대기 중 · n번째`, a stopped thread's red `멈춤`, the last reply's time, Hide AI's
 * line about it, `취소` on a post still waiting for a seat, and where its sessions went at the right end. Under it, while
 * its missions or the sessions it started work or wait on the operator, their lines (`ThreadChildWork`, operator
 * decision 2026-12-10), which leave its dot and its words as they are. A press, or Enter or Space on it, opens the
 * thread, a post with no reply yet too, and so does the lines' room between their own presses; hovered, the bar and its
 * lines light with a thin edge and `›`.
 */
function ReplyBar({ row, places, jobs, bot, selected, cancelFailed, size, child, pulls, onOpen, onCancel, onFilter }: {
  row: DeskThreadRow;
  size: ListSize;
  child: ((thread: number) => ChildWorkActions) | null;
  pulls: RowPulls | null;
  places: RowNames;
  jobs: Readonly<Record<string, DeskJob>>;
  bot: DeskBotFaceOf;
  selected: boolean;
  cancelFailed: boolean;
  onOpen: () => void;
  onCancel?: () => void;
  onFilter?: (project: string) => void;
}) {
  const { t } = useInterfaceTranslation();
  // While its turn runs, the bar says what the thread's own conversation says at its foot, the same line from the same
  // facts (`threadTurnLine`: the running turn the core publishes, else the row's wait), in place of its replies.
  const live = useShellStore((s) => s.deskLive?.threads?.[String(row.number)] ?? null);
  const turn = threadTurnLine(live, row, row.state === "asking", row.waiting_since_unix_ms ?? null);
  const preview = turn ? null : previewText(row, jobs, t);
  const stopped = row.state === "stopped";
  const waiting = row.state === "waiting";
  const showReplyDetails = !waiting && !turn && row.replies > 0;
  const replyAt = showReplyDetails ? row.last_reply_at_unix_ms : undefined;
  const work = child && row.child_work ? row.child_work : null;
  // Its lines' presses, which open what they open for this thread (`ChildWorkActions`), made once for it.
  const working = work !== null;
  const lines = useMemo(() => (child && working ? child(row.number) : null), [child, working, row.number]);
  // The face wears its agent's logo at its corner, whose overhang the bar's words start after (`BotFaceWithDot`).
  const agent = showReplyDetails || turn ? row.agent : null;
  const shownPulls = pulls?.of(row) ?? NO_PULLS;
  // The pull requests of its sessions and their descendants as every row's one mark draws them, right after `답글 n` or
  // the working line's word and before the time, never cut, so Hide AI's line after them is what shortens (operator
  // 2026-12-10). The mark's own press pads it by `xxs`, which `-mx-xxs` takes back, so its dots stand as the time's do.
  const prMark = pulls && shownPulls.length > 0 ? (
    <span className="pointer-events-auto relative -mx-xxs flex shrink-0" data-desk-thread-pr={row.number}>
      <AgentPrMark agent={null} pulls={shownPulls} side="bottom" size={size === "phone" ? "phone" : undefined} onOpen={(pull) => pulls.onOpen(pull, row.number)} />
    </span>
  ) : null;
  const prBeside = prMark ? <><span aria-hidden="true">·</span>{prMark}</> : null;
  return (
    <div className={cn("group/bar relative mt-xs -ml-xs flex min-w-0 flex-col rounded-sm px-xs text-caption text-muted-foreground", size === "phone" && "min-h-(--size-touch-target)")} data-desk-thread-bar={row.number}>
      <RowOverlayButton aria-label={row.title || t("deskBots.row.open")} aria-current={selected ? "true" : undefined} hover={false} onClick={onOpen} className="rounded-sm group-hover/bar:bg-accent group-hover/bar:ring-1 group-hover/bar:ring-inset group-hover/bar:ring-border" data-desk-thread-open={row.number} />
      <span className={cn("pointer-events-none relative flex min-w-0 items-center gap-xs", size === "phone" ? "flex-1" : "h-(--size-control)")}>
        <ThreadMark row={row} data-desk-thread-state={row.state} />
        <BotFaceWithDot face={<BotFace bot={bot} size="bar" />} size="reply" agent={agent} badge={null} />
        {turn ? <span className="flex min-w-0 items-center" data-desk-thread-working={turn.phase}><WorkingLine phase={turn.phase} since={turn.since} place={turn.place} line={turn.line} owl={false} beside={prBeside} /></span> : row.replies > 0 ? (
          // The reply time's hover title needs the pointer, so the words take it and open the thread as the bar does; the
          // PR mark's own press keeps its press from reaching them.
          <RowOverlayPress className="flex shrink-0 items-center gap-xxs" onClick={onOpen}>
            <span className="font-semibold text-subtle-foreground" data-desk-thread-replies={row.replies}>{t("desk.list.replies", { count: row.replies })}</span>
            {prBeside}
            {replyAt != null ? <><span aria-hidden="true">·</span><AgoWords at={replyAt} /></> : null}
          </RowOverlayPress>
        ) : prMark}
        {waiting && !turn ? <span className="shrink-0" data-desk-thread-preview="state">{threadStateWord("waiting", row.wait, t)}</span> : null}
        {stopped ? <span className={cn("shrink-0 font-medium", THREAD_STATE.stopped.tone)} data-desk-thread-stopped="true">{threadStateWord("stopped", null, t)}</span> : null}
        {preview ? <span className="min-w-0 flex-1 truncate text-subtle-foreground" data-desk-thread-preview={preview.summary ? "summary" : "line"}>{preview.text}</span> : <span className="flex-1" />}
        {waiting && onCancel ? (
          <Button variant="text-link" size="inline" className="pointer-events-auto text-caption" data-desk-thread-cancel={row.number} onClick={onCancel}>{t("desk.list.cancel")}</Button>
        ) : null}
        {cancelFailed ? <span className="shrink-0 text-warning" data-desk-thread-cancel-failed={row.number}>{t("desk.list.cancelFailed")}</span> : null}
        {places.projects.length > 0 ? <RowProjects places={places} onFilter={onFilter} /> : null}
        <ChevronRightIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 opacity-0 group-hover/bar:opacity-100" />
      </span>
      {work && lines ? <ThreadChildWork work={work} asking={row.asking_missions ?? NO_MISSIONS} faced={agent !== null} onThread={onOpen} actions={lines} /> : null}
    </div>
  );
}

/**
 * The thread's first post on its row (operator 2026-12-03): up to six lines, and past them `더 보기`, which shows it whole
 * on the row, and `접기`, which folds it again. The row holds only the post's first 1 KiB, which ends in `…` when there is
 * more; `더 보기` then reads the post whole from its thread, as `첫 글 복사` does, keeping it while the row is drawn, and
 * shows the row's part until it comes.
 */
function RowPost({ thread, text, cut, unread, found = null }: { thread: number; text: string; cut: boolean; unread: boolean; /** A find's term, lit where it first stands while the find shows this post. */ found?: string | null }) {
  const { t } = useInterfaceTranslation();
  const block = useRef<HTMLParagraphElement>(null);
  const [whole, setWhole] = useState(false);
  const [full, setFull] = useState<string | null>(null);
  const long = useOverflowing(block, !whole, text) || cut;
  const open = () => {
    setWhole(true);
    if (!cut || full !== null) return;
    void callDeskThreads({ read: { thread } }).then((page) => {
      if (page.ok) setFull(page.value.head.text);
      else useShellStore.getState().noteDiagnostic(`desk thread post: ${page.code}`);
    });
  };
  const unfold = () => (whole ? setWhole(false) : open());
  // A post that quotes a thread (`인용해 말하기`) shows the quote over its words, as its thread's first post does.
  const shownCut = cut && !(whole && full !== null);
  const { quote, words } = splitQuote(whole && full !== null ? full : text);
  // A find's hit on a post longer than its row shows it whole, as 더 보기 does, so the term is lit where it stands.
  useEffect(() => {
    if (found !== null && long) open();
  }, [found, long]);
  return (
    <>
      <p ref={block} className={cn("mt-xxs min-w-0 whitespace-pre-wrap break-words text-subhead leading-relaxed text-foreground", !whole && "line-clamp-6", unread && "font-semibold")} data-desk-thread-text={whole ? (full !== null || !cut ? "whole" : "reading") : long ? "folded" : "short"}>
        {quote ? <QuoteBlock quote={quote} /> : null}
        <FoundWords text={words} term={found} cut={shownCut} />
      </p>
      {long || whole ? (
        <Button variant="text" size="inline" className="self-start text-caption text-muted-foreground" aria-expanded={whole} data-desk-thread-text-toggle="true" onClick={unfold}>
          {t(whole ? "desk.list.postLess" : "desk.list.postMore")}
          {whole ? <ChevronUpIcon aria-hidden="true" /> : <ChevronDownIcon aria-hidden="true" />}
        </Button>
      ) : null}
    </>
  );
}

/** The size a room's list is drawn at: the window's, or the phone's, whose presses reach a finger's height. */
export type ListSize = "desktop" | "phone";

/** What a thread row's bar names of its projects: those other than its bot's start folder (drawing ⑫). */
type RowNames = { add: boolean; projects: readonly DeskThreadProject[] };

const NO_NAMES: RowNames = { add: false, projects: [] };

const NO_MISSIONS: readonly string[] = [];

const NO_PULLS: readonly SessionPull[] = [];

/**
 * The projects at the bar's right end (drawing ⑫): `+ herdr-ide` when the thread also worked where its bot works,
 * the names alone otherwise, a project gone from Hide dimmed; a press shows the first one's threads (B11).
 */
function RowProjects({ places, onFilter }: { places: RowNames; onFilter?: (project: string) => void }) {
  const { t } = useInterfaceTranslation();
  const first = places.projects[0]!;
  const words = (
    <>
      <FolderIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" />
      <span className={cn("min-w-0 truncate", places.add ? "text-foreground" : "text-subtle-foreground")}>
        {places.add ? "+ " : null}
        {places.projects.map((project, index) => (
          <Fragment key={project.id}>
            {index > 0 ? ", " : null}
            <span className={cn(project.gone && "opacity-(--opacity-dimmed)")} data-desk-thread-project-gone={project.gone ? "true" : undefined}>{project.label}</span>
          </Fragment>
        ))}
      </span>
    </>
  );
  const all = places.projects.map((project) => project.label).join(", ");
  const label = places.projects.length > 1 ? all : t("deskBots.project.filter", { name: first.label });
  return onFilter ? (
    <Hint label={label}>
      <Button variant="text-link" size="inline" className="pointer-events-auto min-w-0 gap-xxs text-caption font-normal text-muted-foreground" data-desk-thread-project={first.id} data-desk-thread-project-add={places.add ? "true" : undefined} onClick={() => onFilter(first.id)}>{words}</Button>
    </Hint>
  ) : <span className="flex min-w-0 items-center gap-xxs" title={all} data-desk-thread-project={first.id} data-desk-thread-project-add={places.add ? "true" : undefined}>{words}</span>;
}

/** One day's caption over its first post, the newest day `오늘` (Doop FeedDivider): words and a line, no box. */
function DayCaption({ at }: { at: number }) {
  const { t, i18n } = useInterfaceTranslation();
  const today = sameDay(at, Date.now());
  return (
    <RuleLine align="start" className="px-xl py-sm" data-desk-thread-day="true">
      {today ? t("desk.list.today") : formatDateTime(requireInterfaceLanguage(i18n.language), at, { month: "long", day: "numeric" })}
    </RuleLine>
  );
}

/**
 * The center list (B5-B8, B46): the posts oldest first under their day's caption, `이전 스레드 더 보기` at the top
 * while older threads exist, and the room's empty face (`empty`) while there is none.
 */
/** A find's hit in a room: the post's thread, the term found, and which step brought it. */
export type RoomFound = { thread: number; term: string; at: string };

/**
 * A post of the list with its right-click menu, drawn again only when its own data changes (`sameData`): a key in the
 * box, or the room drawn again for another post, leaves it as it is (mission-132 bot-typing).
 */
const ThreadListRow = memo(function ThreadListRow({ row, working, onOpen, onCancel, onFilter, onAction, ...view }: {
  row: DeskThreadRow;
  size: ListSize;
  child: ((thread: number) => ChildWorkActions) | null;
  pulls: RowPulls | null;
  selected: boolean;
  jobs: Readonly<Record<string, DeskJob>>;
  bot: DeskBotFaceOf | null;
  /** The bot's working project, which the row's bar leaves unnamed. */
  working: string | null;
  grouped: boolean;
  cancelFailed: boolean;
  found: string | null;
  onOpen: (thread: number) => void;
  onCancel?: (thread: number) => void;
  onFilter?: (project: string) => void;
  onAction?: (row: DeskThreadRow, action: ThreadRowAction) => void;
}) {
  const { t } = useInterfaceTranslation();
  const open = useSteady(onOpen)!;
  const cancel = useSteady(onCancel);
  const filter = useSteady(onFilter);
  const act = useSteady(onAction);
  const number = row.number;
  const openThis = useCallback(() => open(number), [open, number]);
  const cancelThis = useCallback(() => cancel?.(number), [cancel, number]);
  const places = useMemo(() => rowProjectNames(row, working), [row, working]);
  const drawn = <DeskThreadRowView {...view} row={row} places={places} onOpen={openThis} onCancel={cancel ? cancelThis : undefined} onFilter={filter} />;
  if (!act) return drawn;
  return (
    <EntryContextMenu label={t("deskBots.row.menu")} title={row.title} items={() => threadRowMenu(row, t)} onSelect={(action) => act(row, action)} data-desk-thread-menu={String(number)}>
      {drawn}
    </EntryContextMenu>
  );
}, sameData);

/** A press on the list the core refused: a 취소 too late, or older threads it could not read. */
export type ListFailure = { kind: "cancel"; thread: number } | { kind: "read" };

export function DeskThreadList({ rows, more, loading = false, failure = null, open, jobs, bot = null, working = null, empty, filtered = null, found = null, size = "desktop", child = null, pulls = null, onMore, onOpen, onCancel, onFilter, onAction }: {
  rows: readonly DeskThreadRow[];
  size?: ListSize;
  /** Where the lines under each bar press to (`ThreadChildWork`); null where none is drawn. */
  child?: ((thread: number) => ChildWorkActions) | null;
  /** Where each bar reads its thread's pull requests and what a press on them opens; null where none is drawn. */
  pulls?: RowPulls | null;
  more: boolean;
  /** The room's bot (PRD Hide Bot 2 D-06). */
  bot?: DeskBotFaceOf | null;
  /** The bot's working project, by id, which its rows leave unnamed (drawing ⑫); null for a bot with none. */
  working?: string | null;
  /** The room's project filter left no row: the list says so with the way back to every project (B11). */
  filtered?: { onClear: () => void } | null;
  /** A find's hit on a post the list holds, by its thread: lit while the find shows it, each step (`at`) bringing it to the middle. */
  found?: RoomFound | null;
  onFilter?: (project: string) => void;
  /** A row's right-click (B12); absent, a row has no menu. */
  onAction?: (row: DeskThreadRow, action: ThreadRowAction) => void;
  loading?: boolean;
  failure?: ListFailure | null;
  open: number | null;
  jobs: Readonly<Record<string, DeskJob>>;
  empty: ReactNode;
  onMore: () => void;
  onOpen: (thread: number) => void;
  /** A waiting post's `취소`; absent where no post is taken back (the phone), so a waiting post offers none. */
  onCancel?: (thread: number) => void;
}) {
  const { t } = useInterfaceTranslation();
  const list = useRef<HTMLDivElement>(null);
  const foundAt = found?.at ?? null;
  useEffect(() => {
    if (foundAt === null) return undefined;
    const box = list.current;
    return bringToMiddle(() => box?.querySelector<HTMLElement>("[data-desk-found] [data-markdown-lit]") ?? box?.querySelector<HTMLElement>("[data-desk-found]") ?? null);
  }, [foundAt]);
  if (filtered && rows.length === 0 && !more) {
    return (
      <p className="flex flex-col items-center gap-xs px-xl pt-xxl text-body text-muted-foreground" data-desk-thread-filtered-empty="true">
        {t("deskBots.filter.empty")}
        <Button variant="text-link" size="inline" onClick={filtered.onClear} data-desk-thread-filter-clear="true">{t("deskBots.filter.clear")}</Button>
      </p>
    );
  }
  if (rows.length === 0 && !more) return <>{empty}</>;
  return (
    <PicturePreview>
    <div ref={list} className="flex min-w-0 flex-col pb-md" aria-label={t("desk.list.label")} data-desk-thread-list={rows.length}>
      {more ? (
        <div className="flex flex-col items-center gap-xs px-xl pt-lg">
          <Button variant="outline" size="sm" className={cn("rounded-full", size === "phone" && "min-h-(--size-touch-target)")} disabled={loading} data-desk-thread-more="true" onClick={onMore}>{t("desk.list.more")}</Button>
          {failure?.kind === "read" ? <p className="text-caption text-warning" data-desk-thread-more-failed="true">{t("desk.list.readFailed")}</p> : null}
        </div>
      ) : null}
      {rows.map((row, index) => {
        const before = index > 0 ? rows[index - 1]! : null;
        const day = before === null || !sameDay(before.at_unix_ms, row.at_unix_ms);
        // A post groups under the one before only when the same writer wrote both: the operator, or the same automation.
        const sameWriter = before !== null && writerOf(before) === writerOf(row);
        return (
          <Fragment key={row.number}>
            {day ? <DayCaption at={row.at_unix_ms} /> : null}
            <ThreadListRow row={row} size={size} child={child} pulls={pulls} selected={open === row.number} jobs={jobs} bot={bot} working={working} grouped={!day && sameWriter && groupsWith(before!.at_unix_ms, row.at_unix_ms)} cancelFailed={failure?.kind === "cancel" && failure.thread === row.number} found={found?.thread === row.number ? found.term : null} onOpen={onOpen} onCancel={onCancel} onFilter={onFilter} onAction={onAction} />
          </Fragment>
        );
      })}
    </div>
    </PicturePreview>
  );
}
