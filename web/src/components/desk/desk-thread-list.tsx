// Hide Bot's center list (PRD hide-bot-threads D-02, D-11, D-16, D-30, D-31,
// B5-B10, B24, B46, B52; Doop page `가독성 (Slack처럼) 12-03`, RoomPost,
// ReplyBar and FeedDivider): one post per thread, oldest first as they were
// posted, each with my face, `나` and when, the words and the files it
// carried, then its reply bar: the bot's face with a status dot, the
// replies, the time and agent of the last reply, and Hide AI's line about it.
// Posts minutes apart group, a day's caption heads its first post and `새 글 N`
// the first one with an unread reply. The rows are the core's
// (`desk_threads`); a press opens the thread at the right.

import { ChevronDownIcon, ChevronRightIcon, ChevronUpIcon, FolderIcon } from "lucide-react";
import { Fragment, useRef, useState, type ReactNode } from "react";
import { BotDot, BotFace, MyFace, type DeskBotFaceOf } from "../bot-mark";
import { EntryContextMenu, type MenuEntry } from "../entry-menu";
import { markdownPlainText } from "../../markdownPlain";
import { formatDateTime } from "../../i18n/format";
import { useInterfaceTranslation } from "../../i18n/client";
import { requireInterfaceLanguage } from "../../i18n/locale";
import { mentionWords } from "../../desk";
import { THREAD_STATE, groupsWith, sameDay, threadStateWord } from "../../deskThreads";
import { AgentLogo } from "../../AgentLogo";
import { agentProductName } from "../../agentAdapters";
import type { DeskJob, DeskThreadRow } from "../../snapshot";
import { rowProjectNames, type ListedProjects, type NamedProject } from "../../deskBots";
import { cn } from "../../lib/utils";
import { PicturePreview } from "../conversation/image-preview";
import { RuleLine } from "../conversation/rule-line";
import { Note } from "../settings-rows";
import { AlertDialog, AlertDialogAction, AlertDialogCancel, AlertDialogContent, AlertDialogDescription, AlertDialogFooter, AlertDialogHeader, AlertDialogTitle } from "../ui/alert-dialog";
import { Button } from "../ui/button";
import { RowOverlayButton } from "../ui/row-button";
import { Hint } from "../ui/tooltip";
import { SentFiles } from "./desk-chat";
import { ThreadClock } from "./thread-clock";
import { useOverflowing } from "./useOverflowing";
import { callDeskThreads } from "../../deskThreadCall";
import { useShellStore } from "../../store";

/**
 * A reply's first line with words once its Markdown marks are dropped (`markdownPlainText`) and its mentions read as
 * their names (`mentionWords`), read over the preview's
 * first 200 characters so a line of marks alone (a code fence's opening) gives way to the words after it; a reply of
 * marks alone and no words shows its first line as written, the only thing it has to show.
 */
function firstWords(reply: string): string {
  const text = mentionWords(reply);
  return markdownPlainText(text).split("\n")[0] || text.split("\n").find((line) => line.trim())?.trim() || text;
}

/**
 * A thread's last reply as one line (B7, D-30): Hide AI's summary of it, else its first line without Markdown marks,
 * else the session its reply started, else the letter it handed.
 */
function previewText(row: DeskThreadRow, jobs: Readonly<Record<string, DeskJob>>, t: ReturnType<typeof useInterfaceTranslation>["t"]): { text: string; summary: boolean } | null {
  const preview = row.preview;
  if (!preview) return null;
  switch (preview.kind) {
    case "text":
      return row.summary !== null ? { text: row.summary, summary: true } : { text: firstWords(preview.text), summary: false };
    case "job": {
      const title = jobs[preview.job_id]?.title;
      return title ? { text: title, summary: false } : null;
    }
    case "handed":
      return { text: t("desk.list.handed", { name: preview.name, line: preview.line }), summary: false };
  }
}

const NO_LISTED: ListedProjects = new Map();

/** The face a room with no bot named stands its replies under: the default bot's, Hide's. */
const HIDE_FACE: DeskBotFaceOf = { default: true, name: "", look: null, photo: null };

/**
 * One post of a room (Doop page `가독성 (Slack처럼) 12-03`, RoomPost): the operator's face, `나` and the time, the post
 * whole up to six lines (bold while a reply is unread) and its files, then its reply bar; a press anywhere opens its
 * thread at the right, and `selected` is the thread open there (the fill and the primary edge). A post `grouped` with
 * the one before it, under five minutes on, drops its face and head and shows its time in the face's column on hover.
 * Unread is the blue dot at the row's left edge alone; the operator's turn is the bar's orange dot. My post never dims.
 */
export function DeskThreadRowView({ row, selected, jobs, bot = null, places = NO_NAMES, grouped = false, cancelFailed = false, onOpen, onCancel, onFilter }: {
  row: DeskThreadRow;
  selected: boolean;
  jobs: Readonly<Record<string, DeskJob>>;
  /** The room's bot, whose face stands at its reply bar (PRD Hide Bot 2 B6); Hide's when null. */
  bot?: DeskBotFaceOf | null;
  /** What its bar names of the projects it worked in (`rowProjectNames`, drawing ⑫). */
  places?: RowNames;
  grouped?: boolean;
  cancelFailed?: boolean;
  onOpen: () => void;
  onCancel?: () => void;
  /** A press on the project at the bar's right end: the room shows that project's threads (B11). */
  onFilter?: (project: string) => void;
}) {
  const { t } = useInterfaceTranslation();
  const shownFiles = row.attachments.length;
  return (
    <div
      className={cn("group/thread relative grid grid-cols-[var(--size-control)_1fr] gap-md px-xl pb-[calc(var(--spacing-sm)+var(--spacing-xxs))]", grouped ? "pt-none" : "pt-[calc(var(--spacing-sm)+var(--spacing-xxs))]", selected ? "bg-selected shadow-[inset_var(--size-selected-edge)_0_0_var(--primary)]" : "hover:bg-accent")}
      data-desk-thread-row={row.number}
      data-desk-thread-grouped={grouped ? "true" : undefined}
      data-desk-thread-selected={selected ? "true" : undefined}
      data-desk-thread-unread={row.unread ? "true" : undefined}
    >
      <RowOverlayButton aria-label={row.title} hover={false} aria-current={selected ? "true" : undefined} onClick={onOpen} data-desk-thread-open={row.number} />
      {row.unread ? <BotDot dot="unread" className={cn("pointer-events-none absolute left-md size-(--size-status-mark) -translate-x-1/2 -translate-y-1/2 ring-0", grouped ? "top-[calc(var(--text-subhead)*0.8)]" : "top-[calc(var(--spacing-sm)+var(--spacing-xxs)+var(--size-control)/2)]")} data-desk-thread-dot="unread" /> : null}
      {grouped ? (
        <span aria-hidden="true" className="pointer-events-none relative flex h-[calc(var(--text-subhead)*1.6)] items-center justify-end opacity-0 group-hover/thread:opacity-100"><ThreadClock at={row.at_unix_ms} className="tracking-tight" /></span>
      ) : <MyFace className="pointer-events-none relative" />}
      <div className="pointer-events-none relative flex min-w-0 flex-col">
        {grouped ? null : (
          <div className="flex items-baseline gap-sm">
            <b className="text-body font-semibold text-foreground">{t("desk.list.me")}</b>
            <ThreadClock at={row.at_unix_ms} />
          </div>
        )}
        {row.text ? <RowPost thread={row.number} text={row.text} cut={row.text_cut} unread={row.unread} /> : null}
        {shownFiles > 0 ? (
          <div className="mt-xs self-start [&_button]:pointer-events-auto" data-desk-thread-files={row.files}>
            <SentFiles attachments={row.attachments} small row more={row.files - shownFiles} />
          </div>
        ) : row.files > 0 ? <p className="mt-xxs text-caption text-muted-foreground" data-desk-thread-files={row.files}>{t("desk.list.files", { count: row.files })}</p> : null}
        <ReplyBar row={row} places={places} jobs={jobs} bot={bot ?? HIDE_FACE} selected={selected} cancelFailed={cancelFailed} onOpen={onOpen} onCancel={onCancel} onFilter={onFilter} />
      </div>
    </div>
  );
}

/**
 * A post's reply bar (Doop ReplyBar): the bot's face with the core's status
 * mark as a dot on its upper-right corner, as a sidebar tile wears its dot (`BotDot`; working grey and breathing, the
 * operator's turn orange, a seat's wait still and faint, none at rest; operator 2026-12-04), `답글 n` in bold, a seat's
 * wait in its words `대기 중 · n번째`, a stopped thread's red `멈춤`, the last reply's time and agent logo, Hide AI's
 * line about it, `취소` on a post still waiting for a seat, and where its sessions went at the right end. A press opens
 * the thread; hovered it lights with a thin edge and `›`.
 */
function ReplyBar({ row, places, jobs, bot, selected, cancelFailed, onOpen, onCancel, onFilter }: {
  row: DeskThreadRow;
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
  const preview = previewText(row, jobs, t);
  const stopped = row.state === "stopped";
  const waiting = row.state === "waiting";
  const showReplyTime = !waiting && row.replies > 0;
  return (
    <div className="group/bar pointer-events-auto relative mt-xs -ml-xs flex h-(--size-control) min-w-0 items-center gap-sm rounded-sm px-xs text-caption text-muted-foreground" data-desk-thread-bar={row.number}>
      <RowOverlayButton aria-label={t("deskBots.row.open")} tabIndex={-1} hover={false} onClick={onOpen} className="rounded-sm group-hover/bar:bg-accent group-hover/bar:ring-1 group-hover/bar:ring-inset group-hover/bar:ring-border" data-desk-thread-bar-open={row.number} />
      <span className="pointer-events-none relative flex min-w-0 flex-1 items-center gap-sm">
        <span className="relative flex shrink-0">
          <BotFace bot={bot} size="bar" />
          <BotDot mark={row.mark} read={row.mark_read} className={cn("absolute -top-xxs -right-xxs ring-(length:--size-reply-bar-dot-ring)", selected ? "ring-selected group-hover/bar:ring-accent" : "group-hover/thread:ring-accent")} data-desk-thread-state={row.state} />
        </span>
        {row.replies > 0 ? <span className="shrink-0 font-semibold text-subtle-foreground" data-desk-thread-replies={row.replies}>{t("desk.list.replies", { count: row.replies })}</span> : null}
        {waiting ? <span className="shrink-0" data-desk-thread-preview="state">{threadStateWord("waiting", row.wait, t)}</span> : null}
        {stopped ? <span className={cn("shrink-0 font-medium", THREAD_STATE.stopped.tone)} data-desk-thread-stopped="true">{threadStateWord("stopped", null, t)}</span> : null}
        {showReplyTime ? (
          <>
            <span aria-hidden="true">·</span>
            <span className="flex shrink-0 items-center gap-xxs">
              <ThreadClock at={row.last_at_unix_ms} />
              {row.agent ? <><AgentLogo kind={row.agent} className="size-(--size-icon-sm)!" /><span className="sr-only">{agentProductName(row.agent)}</span></> : null}
            </span>
            {preview ? <span aria-hidden="true">·</span> : null}
          </>
        ) : null}
        {preview ? <span className="min-w-0 flex-1 truncate text-subtle-foreground" data-desk-thread-preview={preview.summary ? "summary" : "line"}>{preview.text}</span> : <span className="flex-1" />}
        {waiting && onCancel ? (
          <Button variant="text-link" size="inline" className="pointer-events-auto text-caption" data-desk-thread-cancel={row.number} onClick={onCancel}>{t("desk.list.cancel")}</Button>
        ) : null}
        {cancelFailed ? <span className="shrink-0 text-warning" data-desk-thread-cancel-failed={row.number}>{t("desk.list.cancelFailed")}</span> : null}
        {places.projects.length > 0 ? <RowProjects places={places} onFilter={onFilter} /> : null}
        <ChevronRightIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 opacity-0 group-hover/bar:opacity-100" />
      </span>
    </div>
  );
}

/**
 * The thread's first post on its row (operator 2026-12-03): up to six lines, and past them `더 보기`, which shows it whole
 * on the row, and `접기`, which folds it again. The row holds only the post's first 1 KiB, which ends in `…` when there is
 * more; `더 보기` then reads the post whole from its thread, as `첫 글 복사` does, keeping it while the row is drawn, and
 * shows the row's part until it comes. The rest of the row still opens the thread.
 */
function RowPost({ thread, text, cut, unread }: { thread: number; text: string; cut: boolean; unread: boolean }) {
  const { t } = useInterfaceTranslation();
  const block = useRef<HTMLParagraphElement>(null);
  const [whole, setWhole] = useState(false);
  const [full, setFull] = useState<string | null>(null);
  const long = useOverflowing(block, !whole, text) || cut;
  const unfold = () => {
    setWhole(!whole);
    if (whole || !cut || full !== null) return;
    void callDeskThreads({ read: { thread } }).then((page) => {
      if (page.ok) setFull(page.value.head.text);
      else useShellStore.getState().noteDiagnostic(`desk thread post: ${page.code}`);
    });
  };
  return (
    <>
      <p ref={block} className={cn("mt-xxs min-w-0 whitespace-pre-wrap break-words text-subhead leading-relaxed text-foreground", !whole && "line-clamp-6", unread && "font-semibold")} data-desk-thread-text={whole ? (full !== null || !cut ? "whole" : "reading") : long ? "folded" : "short"}>
        {whole && full !== null ? full : cut ? `${text}…` : text}
      </p>
      {long || whole ? (
        <Button variant="text" size="inline" className="pointer-events-auto self-start text-caption text-muted-foreground" aria-expanded={whole} data-desk-thread-text-toggle="true" onClick={unfold}>
          {t(whole ? "desk.list.postLess" : "desk.list.postMore")}
          {whole ? <ChevronUpIcon aria-hidden="true" /> : <ChevronDownIcon aria-hidden="true" />}
        </Button>
      ) : null}
    </>
  );
}

/**
 * Where a thread's sessions went (PRD Hide Bot 2 D-14, B10): the first registered project's name with `+n` for the
 * rest, after the counts; a press shows that project's threads alone (B11), the rest in its hint.
 */
/** What a thread row's bar names of its projects: those other than its bot's working project (drawing ⑫). */
type RowNames = { add: boolean; projects: readonly NamedProject[] };

const NO_NAMES: RowNames = { add: false, projects: [] };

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

/** What a thread row's right-click offers (PRD Hide Bot 2 D-13, B12, drawing ③). */
export type ThreadRowAction = "open" | "unread" | "mention" | "copy" | "stop" | "cancel" | "delete";

function rowMenu(row: DeskThreadRow, t: ReturnType<typeof useInterfaceTranslation>["t"]): MenuEntry<ThreadRowAction>[] {
  return [
    { id: "open", label: t("deskBots.row.open"), unavailable: null, shortcut: "↵" },
    { id: "unread", label: t("deskBots.row.unread"), unavailable: row.replies === 0 ? t("deskBots.row.unreadNone") : row.unread ? t("deskBots.row.unreadAlready") : null },
    { id: "mention", label: t("deskBots.row.mention"), unavailable: null, separated: true },
    { id: "copy", label: t("deskBots.row.copy"), unavailable: null },
    { id: "stop", label: t("deskBots.row.stop"), unavailable: row.state === "thinking" ? null : t("deskBots.row.stopNone"), separated: true },
    { id: "cancel", label: t("deskBots.row.cancel"), unavailable: row.state === "waiting" ? null : t("deskBots.row.cancelNone") },
    { id: "delete", label: t("deskBots.row.delete"), unavailable: null, separated: true, destructive: true },
  ];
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
/** A press on the list the core refused: a 취소 too late, or older threads it could not read. */
export type ListFailure = { kind: "cancel"; thread: number } | { kind: "read" };

export function DeskThreadList({ rows, more, loading = false, failure = null, open, jobs, bot = null, working = null, listed = NO_LISTED, empty, filtered = null, onMore, onOpen, onCancel, onFilter, onAction }: {
  rows: readonly DeskThreadRow[];
  more: boolean;
  /** The room's bot (PRD Hide Bot 2 D-06). */
  bot?: DeskBotFaceOf | null;
  /** The bot's working project, by id, which its rows leave unnamed (drawing ⑫); null for a bot with none. */
  working?: string | null;
  /** The projects Hide lists now, by id with their names: a project a row recorded that is not here is drawn dimmed. */
  listed?: ListedProjects;
  /** The room's project filter left no row: the list says so with the way back to every project (B11). */
  filtered?: { onClear: () => void } | null;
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
  onCancel: (thread: number) => void;
}) {
  const { t } = useInterfaceTranslation();
  if (filtered && rows.length === 0 && !more) {
    return (
      <p className="flex flex-col items-center gap-xs px-xl pt-xxl text-body text-muted-foreground" data-desk-thread-filtered-empty="true">
        {t("deskBots.filter.empty")}
        <Button variant="text-link" size="inline" onClick={filtered.onClear} data-desk-thread-filter-clear="true">{t("deskBots.filter.clear")}</Button>
      </p>
    );
  }
  if (rows.length === 0 && !more) return <>{empty}</>;
  // `새 글 N` stands over the first post with a reply not read yet and counts them all.
  const firstUnread = rows.findIndex((row) => row.unread);
  const unread = rows.filter((row) => row.unread).length;
  return (
    <PicturePreview>
    <div className="flex min-w-0 flex-col pb-md" aria-label={t("desk.list.label")} data-desk-thread-list={rows.length}>
      {more ? (
        <div className="flex flex-col items-center gap-xs px-xl pt-lg">
          <Button variant="outline" size="sm" className="rounded-full" disabled={loading} data-desk-thread-more="true" onClick={onMore}>{t("desk.list.more")}</Button>
          {failure?.kind === "read" ? <p className="text-caption text-warning" data-desk-thread-more-failed="true">{t("desk.list.readFailed")}</p> : null}
        </div>
      ) : null}
      {rows.map((row, index) => {
        const before = index > 0 ? rows[index - 1]! : null;
        const day = before === null || !sameDay(before.at_unix_ms, row.at_unix_ms);
        const fresh = index === firstUnread;
        const view = <DeskThreadRowView row={row} selected={open === row.number} jobs={jobs} bot={bot} places={rowProjectNames(row, working, listed)} grouped={!day && !fresh && groupsWith(before!.at_unix_ms, row.at_unix_ms)} cancelFailed={failure?.kind === "cancel" && failure.thread === row.number} onOpen={() => onOpen(row.number)} onCancel={() => onCancel(row.number)} onFilter={onFilter} />;
        return (
          <Fragment key={row.number}>
            {day ? <DayCaption at={row.at_unix_ms} /> : null}
            {fresh ? <RuleLine align="start" tone="new" className="px-xl py-sm" data-desk-thread-new={String(unread)}>{t("desk.list.newPosts", { count: unread })}</RuleLine> : null}
            {onAction ? (
              <EntryContextMenu label={t("deskBots.row.menu")} title={row.title} items={() => rowMenu(row, t)} onSelect={(action) => onAction(row, action)} data-desk-thread-menu={String(row.number)}>
                {view}
              </EntryContextMenu>
            ) : view}
          </Fragment>
        );
      })}
    </div>
    </PicturePreview>
  );
}

/**
 * `스레드 지우기…`'s one question (operator 2026-12-03): the thread's conversation goes and cannot come back, and the
 * sessions it started that still run keep running. The window stays until the core answers, so a refusal is said here.
 */
export function ThreadDeleteDialog({ row, busy, failed, onConfirm, onClose }: { row: DeskThreadRow | null; busy: boolean; failed: boolean; onConfirm: () => void; onClose: () => void }) {
  const { t } = useInterfaceTranslation();
  const running = row?.running ?? 0;
  return (
    <AlertDialog open={row !== null} onOpenChange={(next) => (next ? undefined : onClose())}>
      {row ? (
        <AlertDialogContent data-desk-thread-delete={row.number}>
          <AlertDialogHeader>
            <AlertDialogTitle className="break-keep">{t("deskBots.threadDelete.title", { title: row.title })}</AlertDialogTitle>
            <AlertDialogDescription className="break-keep">
              {t("deskBots.threadDelete.body")}
              {running > 0 ? <> {t("deskBots.threadDelete.running", { count: running })}</> : null}
            </AlertDialogDescription>
          </AlertDialogHeader>
          {failed ? <Note tone="error" data-desk-thread-delete-failed="true">{t("deskBots.threadDelete.failed")}</Note> : null}
          <AlertDialogFooter>
            <AlertDialogCancel>{t("deskBots.delete.cancel")}</AlertDialogCancel>
            <AlertDialogAction variant="destructive" disabled={busy} onClick={(event) => {
              event.preventDefault();
              onConfirm();
            }} data-desk-thread-delete-confirm="true">{t("deskBots.threadDelete.confirm")}</AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      ) : null}
    </AlertDialog>
  );
}
