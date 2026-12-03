// Hide Bot's center list (PRD hide-bot-threads D-02, D-11, D-16, D-30, D-31,
// B5-B10, B24, B46, B52; Doop ThreadRoot, mockups row-polish-v2 U1 and
// row-files F1): one row per post, oldest first as they were posted, each
// with who wrote it and when, the words and the files it carried, Hide Bot's
// last reply as one line after the agent that wrote it, and one footer of the
// thread's state and its counts; a thread with a reply no window read has a
// dot at its left edge. The rows are the core's (`desk_threads`); a press
// opens the thread at the right.

import { Fragment, type ReactNode } from "react";
import { AgentMark } from "../../AgentMark";
import { HideBotFace } from "../bot-mark";
import { markdownPlainText } from "../../markdownPlain";
import { formatDateTime } from "../../i18n/format";
import { useInterfaceTranslation } from "../../i18n/client";
import { requireInterfaceLanguage } from "../../i18n/locale";
import { THREAD_STATE, sameDay, threadStateWord } from "../../deskThreads";
import { agentProductName } from "../../agentAdapters";
import type { DeskJob, DeskThreadRow } from "../../snapshot";
import { cn } from "../../lib/utils";
import { StatusMark } from "../status-mark";
import { PicturePreview } from "../conversation/image-preview";
import { Button } from "../ui/button";
import { RowOverlayButton } from "../ui/row-button";
import { SentFiles } from "./desk-chat";

/**
 * A thread's last reply as one line (B7, D-30): Hide AI's summary of it, else its first line without Markdown marks,
 * else the session its reply started, else the letter it handed.
 */
/**
 * A reply's first line with words once its Markdown marks are dropped (`markdownPlainText`), read over the preview's
 * first 200 characters so a line of marks alone (a code fence's opening) gives way to the words after it; a reply of
 * marks alone and no words shows its first line as written, the only thing it has to show.
 */
function firstWords(text: string): string {
  return markdownPlainText(text).split("\n")[0] || text.split("\n").find((line) => line.trim())?.trim() || text;
}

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

/** A clock time in the operator's language, as a session record's line draws it. */
export function ThreadClock({ at, className }: { at: number; className?: string }) {
  const { i18n } = useInterfaceTranslation();
  return <time className={cn("shrink-0 text-micro text-muted-foreground", className)} dateTime={new Date(at).toISOString()}>{formatDateTime(requireInterfaceLanguage(i18n.language), at, { hour: "2-digit", minute: "2-digit", hour12: false })}</time>;
}

/** A row's counts after its state (B8): `답글 n · 세션 n`, a zero count left out. */
function countsText(row: Pick<DeskThreadRow, "replies" | "sessions">, t: ReturnType<typeof useInterfaceTranslation>["t"]): string | null {
  const counts = [row.replies > 0 ? t("desk.list.replies", { count: row.replies }) : null, row.sessions > 0 ? t("desk.list.sessions", { count: row.sessions }) : null].filter(Boolean);
  return counts.length ? counts.join(" · ") : null;
}

/**
 * One post (Doop ThreadRoot, mockups U1, V1 and row-final): a press opens its thread at the right; `selected` is the
 * thread open there (the hover fill and the primary edge). Its first line is who wrote it and when, then the post, bold
 * while a reply is unread. Its second line is a sidebar task row's (D-30): the core's status mark for its state (a
 * turn while its ask stands in Needs You, dimmed once a read question left it, the working dot, the working-colour
 * ring for a seat, the resting ring), the agent, then Hide AI's line about the last reply, one type step under the post
 * and muted. Unread is the mark at the row's left edge alone, the operator's turn for a question, gone once the replies are
 * read even while a card or a native question still waits; no row has a fill or dims as a whole. The last line is
 * `답글 n · 세션 n`, a stopped thread's red `멈춤` before it, and `취소` on a post still waiting for a seat (B8, B10, B24).
 */
export function DeskThreadRowView({ row, selected, jobs, cancelFailed = false, onOpen, onCancel }: { row: DeskThreadRow; selected: boolean; jobs: Readonly<Record<string, DeskJob>>; cancelFailed?: boolean; onOpen: () => void; onCancel?: () => void }) {
  const { t } = useInterfaceTranslation();
  const preview = previewText(row, jobs, t);
  const counts = countsText(row, t);
  const asking = row.unread && row.state === "asking";
  const stopped = row.state === "stopped";
  // The second line (D-30, as a sidebar task row): the state's mark, the agent, then the reply's line, or the state's
  // word while there is no reply yet (`대기 중 · 2번째`); a done or stopped thread with no reply has none.
  const line = preview
    ? { kind: preview.summary ? "summary" : "line", text: preview.text }
    : row.state === "done" || stopped ? null : { kind: "state", text: threadStateWord(row.state, row.wait, t) };
  const shownFiles = row.attachments.length;
  return (
    <div
      className={cn("group/thread relative grid grid-cols-[var(--size-settings-field)_1fr] gap-md px-xl py-md hover:bg-accent", selected && "bg-accent shadow-[inset_2px_0_0_var(--primary)]")}
      data-desk-thread-row={row.number}
      data-desk-thread-selected={selected ? "true" : undefined}
      data-desk-thread-unread={row.unread ? (asking ? "asking" : "true") : undefined}
    >
      <RowOverlayButton aria-label={row.title} hover={false} aria-current={selected ? "true" : undefined} onClick={onOpen} data-desk-thread-open={row.number} />
      {row.unread ? <StatusMark mark={asking ? "turn" : "unread"} className="pointer-events-none absolute top-[calc(var(--spacing-md)_+_var(--size-settings-field)_/_2)] left-md -translate-x-1/2 -translate-y-1/2" data-desk-thread-dot={asking ? "asking" : "unread"} /> : null}
      <span aria-hidden="true" className="pointer-events-none relative flex size-(--size-settings-field) items-center justify-center rounded-md bg-secondary text-caption font-semibold text-subtle-foreground">{t("desk.list.me")}</span>
      <div className="pointer-events-none relative flex min-w-0 flex-col">
        <div className="flex items-baseline gap-sm">
          <b className="text-body font-semibold text-foreground">{t("desk.list.me")}</b>
          <ThreadClock at={row.at_unix_ms} />
        </div>
        {row.text ? <p className={cn("mt-xxs min-w-0 truncate text-subhead text-foreground", row.unread && "font-semibold")} data-desk-thread-text="true">{row.text}</p> : null}
        {shownFiles > 0 ? (
          <div className="mt-xs self-start [&_button]:pointer-events-auto" data-desk-thread-files={row.files}>
            <SentFiles attachments={row.attachments} small row more={row.files - shownFiles} />
          </div>
        ) : row.files > 0 ? <p className="mt-xxs text-caption text-muted-foreground" data-desk-thread-files={row.files}>{t("desk.list.files", { count: row.files })}</p> : null}
        {line ? (
          <p className="mt-xs flex min-w-0 items-center gap-sm text-body text-muted-foreground" data-desk-thread-preview={line.kind}>
            <StatusMark mark={row.mark} read={row.mark_read} data-desk-thread-state={row.state} />
            {row.agent ? <span title={agentProductName(row.agent)} className="inline-flex shrink-0"><AgentMark kind={row.agent} className="size-(--size-tree-mark)" /></span> : <HideBotFace className="size-(--size-tree-mark)" />}
            <span className="min-w-0 truncate">{line.text}</span>
          </p>
        ) : null}
        {stopped || counts || cancelFailed || (row.state === "waiting" && onCancel) ? (
          <div className="mt-sm flex min-w-0 items-center gap-md text-caption text-muted-foreground">
            {stopped ? <span className={cn("font-medium", THREAD_STATE.stopped.tone)} data-desk-thread-stopped="true">{threadStateWord("stopped", null, t)}</span> : null}
            {counts ? <span data-desk-thread-replies={row.replies} data-desk-thread-sessions={row.sessions}>{counts}</span> : null}
            {row.state === "waiting" && onCancel ? (
              <Button variant="text-link" size="inline" className="pointer-events-auto text-caption" data-desk-thread-cancel={row.number} onClick={onCancel}>{t("desk.list.cancel")}</Button>
            ) : null}
            {cancelFailed ? <span className="text-warning" data-desk-thread-cancel-failed={row.number}>{t("desk.list.cancelFailed")}</span> : null}
          </div>
        ) : null}
      </div>
    </div>
  );
}

/** One day's caption over its first post, the newest day `오늘` (frame ①): words and a line, no box. */
function DayCaption({ at }: { at: number }) {
  const { t, i18n } = useInterfaceTranslation();
  const today = sameDay(at, Date.now());
  return (
    <div className="flex items-center gap-md px-xl pt-md pb-xs text-caption text-muted-foreground" data-desk-thread-day="true">
      <span className="shrink-0">{today ? t("desk.list.today") : formatDateTime(requireInterfaceLanguage(i18n.language), at, { month: "long", day: "numeric" })}</span>
      <span aria-hidden="true" className="h-px flex-1 bg-border" />
    </div>
  );
}

/**
 * The center list (B5-B8, B46): the posts oldest first under their day's caption, `이전 스레드 더 보기` at the top
 * while older threads exist, and the room's empty face (`empty`) while there is none.
 */
/** A press on the list the core refused: a 취소 too late, or older threads it could not read. */
export type ListFailure = { kind: "cancel"; thread: number } | { kind: "read" };

export function DeskThreadList({ rows, more, loading = false, failure = null, open, jobs, empty, onMore, onOpen, onCancel }: {
  rows: readonly DeskThreadRow[];
  more: boolean;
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
  if (rows.length === 0 && !more) return <>{empty}</>;
  return (
    <PicturePreview>
    <div className="flex min-w-0 flex-col pb-md" aria-label={t("desk.list.label")} data-desk-thread-list={rows.length}>
      {more ? (
        <div className="flex flex-col items-center gap-xs px-xl pt-lg">
          <Button variant="outline" size="sm" className="rounded-full" disabled={loading} data-desk-thread-more="true" onClick={onMore}>{t("desk.list.more")}</Button>
          {failure?.kind === "read" ? <p className="text-caption text-warning" data-desk-thread-more-failed="true">{t("desk.list.readFailed")}</p> : null}
        </div>
      ) : null}
      {rows.map((row, index) => (
        <Fragment key={row.number}>
          {index === 0 || !sameDay(rows[index - 1]!.at_unix_ms, row.at_unix_ms) ? <DayCaption at={row.at_unix_ms} /> : null}
          <DeskThreadRowView row={row} selected={open === row.number} jobs={jobs} cancelFailed={failure?.kind === "cancel" && failure.thread === row.number} onOpen={() => onOpen(row.number)} onCancel={() => onCancel(row.number)} />
        </Fragment>
      ))}
    </div>
    </PicturePreview>
  );
}
