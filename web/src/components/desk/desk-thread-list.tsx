// Hide Bot's center list (PRD hide-bot-threads D-02, D-11, D-16, B5-B9,
// B24, B46, B52; Doop ThreadRoot): one row per post, oldest first as they
// were posted, each with who wrote it and when, the words, Hide Bot's last
// reply as one line, and one footer of the thread's state, its replies and
// its sessions. The rows are the core's (`desk_threads`); a press opens the
// thread at the right.

import { Fragment, type ReactNode } from "react";
import { AgentMark, HideBotFace } from "../../AgentMark";
import { formatDateTime } from "../../i18n/format";
import { useInterfaceTranslation } from "../../i18n/client";
import { requireInterfaceLanguage } from "../../i18n/locale";
import { THREAD_STATE, sameDay, threadStateWord } from "../../deskThreads";
import { agentProductName } from "../../agentAdapters";
import type { DeskJob, DeskThreadRow } from "../../snapshot";
import { cn } from "../../lib/utils";
import { StatusMark } from "../status-mark";
import { Button } from "../ui/button";
import { RowOverlayButton } from "../ui/row-button";

/** A thread's last reply as one line (B7): its words, else the session its reply started, else the letter it handed. */
function previewText(row: DeskThreadRow, jobs: Readonly<Record<string, DeskJob>>, t: ReturnType<typeof useInterfaceTranslation>["t"]): string | null {
  const preview = row.preview;
  if (!preview) return null;
  switch (preview.kind) {
    case "text":
      return preview.text;
    case "job":
      return jobs[preview.job_id]?.title ?? null;
    case "handed":
      return t("desk.list.handed", { name: preview.name, line: preview.line });
  }
}

/** A clock time in the operator's language, as a session record's line draws it. */
export function ThreadClock({ at, className }: { at: number; className?: string }) {
  const { i18n } = useInterfaceTranslation();
  return <time className={cn("shrink-0 text-micro text-muted-foreground", className)} dateTime={new Date(at).toISOString()}>{formatDateTime(requireInterfaceLanguage(i18n.language), at, { hour: "2-digit", minute: "2-digit", hour12: false })}</time>;
}

/** A thread's state as its footer says it (D-11, B8): its mark and word, in its colour. */
export function ThreadStateWord({ row, className }: { row: Pick<DeskThreadRow, "state" | "wait">; className?: string }) {
  const { t } = useInterfaceTranslation();
  const look = THREAD_STATE[row.state];
  return (
    <span className={cn("inline-flex items-center gap-xs", look.tone, className)} data-desk-thread-state={row.state}>
      <StatusMark mark={look.mark} read={row.state === "done" || row.state === "waiting"} />
      {threadStateWord(row.state, row.wait, t)}
    </span>
  );
}

/**
 * One post (Doop ThreadRoot): a press opens its thread at the right; `selected` is the thread open there (the hover
 * fill and the primary edge). A post still waiting for a seat carries `취소`, which takes it back into the box (B24).
 */
export function DeskThreadRowView({ row, selected, jobs, cancelFailed = false, onOpen, onCancel }: { row: DeskThreadRow; selected: boolean; jobs: Readonly<Record<string, DeskJob>>; cancelFailed?: boolean; onOpen: () => void; onCancel?: () => void }) {
  const { t } = useInterfaceTranslation();
  // A thread answering a follow-up keeps its last answer and counts (B7, B8); only a new post, with none yet, shows its state alone.
  const preview = previewText(row, jobs, t);
  const counted = (row.state !== "thinking" && row.state !== "waiting") || row.replies > 0 || row.sessions > 0;
  const words = row.text || (row.files > 0 ? t("desk.list.files", { count: row.files }) : row.title);
  return (
    <div
      className={cn("group/thread relative grid grid-cols-[var(--size-settings-field)_1fr] gap-md px-xl py-md hover:bg-accent", selected && "bg-accent shadow-[inset_2px_0_0_var(--primary)]", row.state === "done" && "opacity-(--opacity-secondary)")}
      data-desk-thread-row={row.number}
      data-desk-thread-selected={selected ? "true" : undefined}
      data-desk-thread-unread={row.unread ? "true" : undefined}
    >
      <RowOverlayButton aria-label={row.title} hover={false} aria-current={selected ? "true" : undefined} onClick={onOpen} data-desk-thread-open={row.number} />
      <span aria-hidden="true" className="pointer-events-none relative flex size-(--size-settings-field) items-center justify-center rounded-md bg-secondary text-caption font-semibold text-subtle-foreground">{t("desk.list.me")}</span>
      <div className="pointer-events-none relative flex min-w-0 flex-col">
        <div className="flex items-baseline gap-sm">
          <b className="text-body font-semibold text-foreground">{t("desk.list.me")}</b>
          <ThreadClock at={row.at_unix_ms} />
        </div>
        <p className="mt-xxs min-w-0 truncate text-subhead text-foreground" data-desk-thread-text="true">{words}</p>
        {preview ? (
          <p className="mt-xs flex min-w-0 items-center gap-sm text-body text-subtle-foreground" data-desk-thread-preview="true">
            <HideBotFace className="size-(--size-tree-mark)" />
            <span className="min-w-0 truncate">{preview}</span>
          </p>
        ) : null}
        <div className="mt-sm flex min-w-0 items-center gap-md text-caption font-medium text-muted-foreground">
          {row.agent ? <span title={agentProductName(row.agent)} className="inline-flex"><AgentMark kind={row.agent} className="size-(--size-icon)" /></span> : null}
          <ThreadStateWord row={row} />
          {counted ? <span className="font-semibold text-subtle-foreground" data-desk-thread-replies={row.replies}>{t("desk.list.replies", { count: row.replies })}</span> : null}
          {counted ? <span data-desk-thread-sessions={row.sessions}>{t("desk.list.sessions", { count: row.sessions })}</span> : null}
          {row.unread ? <span className="inline-flex items-center gap-xs text-agent-working" data-desk-thread-new="true"><StatusMark mark="unread" className="text-agent-working" />{t("desk.list.unread")}</span> : null}
          {row.state === "waiting" && onCancel ? (
            <Button variant="text-link" size="inline" className="pointer-events-auto text-caption" data-desk-thread-cancel={row.number} onClick={onCancel}>{t("desk.list.cancel")}</Button>
          ) : null}
          {cancelFailed ? <span className="text-warning" data-desk-thread-cancel-failed={row.number}>{t("desk.list.cancelFailed")}</span> : null}
        </div>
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
  );
}
