// A run's calls opened (Doop canvas IU3tK-WzHi, page 0ucZMgE3Ih, frame fXcC-a1HGH "A · 차분한 한 줄 + 목록에서 눌러 상세",
// operator 2026-12-18): one bordered list, each call a row of one height whose columns line up down the list (its
// kind's mark, its kind in a word, what it worked on in mono cut with `…`, and at the right its state's dot and how
// long it took where the record says so), and a pressed row opens under itself to the whole command with a copy
// action, what came out (about twelve lines, then `전체 보기`), why it failed in red and a change's lines. Plain values
// in, no screen state but which row is open: the desktop and the phone draw it alike.

import { BrainIcon, ListChecksIcon } from "lucide-react";
import { useId, useState, type ReactNode } from "react";
import { callName, failedCallReason, type AcpToolKind, type ThreadLine } from "../../desk";
import type { MessageKey } from "../../i18n/catalogs";
import { requireInterfaceLanguage } from "../../i18n/locale";
import { useInterfaceTranslation } from "../../i18n/translator";
import { cn } from "../../lib/utils";
import { formatElapsed, useRunningClock } from "../elapsed";
import { Button } from "../ui/button";
import { RowButton } from "../ui/row-button";
import { diffCounts, diffLines } from "./diff";
import { toolMark, type ToolLine, type ToolRun, type TrailSummary } from "./rows";
import { ChangeCounts, ToolMarkIcon, ToolRunLine } from "./tool-lines";

/** The lines of what came out a row shows before `전체 보기`. */
export const RESULT_LINES = 12;

const KIND_WORD: Record<AcpToolKind, MessageKey> = {
  execute: "conversation.kind.command",
  read: "conversation.kind.read",
  search: "conversation.kind.search",
  edit: "conversation.kind.edit",
  delete: "conversation.kind.edit",
  move: "conversation.kind.edit",
  fetch: "conversation.kind.web",
  think: "conversation.kind.thought",
  switch_mode: "conversation.kind.other",
  other: "conversation.kind.other",
};

/** The list's reading size: the desktop's caption, or the phone's body text with rows a finger's height. */
export type RunListSize = "desktop" | "phone";

/**
 * A run's lines as one bordered list (`run.lines`): its calls, its thoughts and its plans in the order they came.
 * `thoughtMs` is how long the agent thought before the run, said on its first thought; `onCopy` copies a command
 * (none leaves the copy out); `other` draws a plan's own body when its row opens.
 */
export function RunList({ lines, thoughtMs = null, size = "desktop", onCopy, other, initial = null }: { lines: readonly ThreadLine[]; thoughtMs?: number | null; size?: RunListSize; onCopy?: (text: string) => void; other?: (line: ThreadLine) => ReactNode; /** The row that stands open at first, by its place (the gallery's). */ initial?: number | null }) {
  const firstThought = lines.find((line) => line.kind === "thought");
  const rows = lines.filter((line) => line.kind === "tool" || line.kind === "thought" || line.kind === "plan" || (line.kind === "hide" && line.part.kind === "plan"));
  const [opened, setOpened] = useState<string | null>(initial === null || !rows[initial] ? null : lineKey(rows[initial], initial));
  if (rows.length === 0) return null;
  return (
    <div role="list" className={cn("grid min-w-0 grid-cols-[auto_auto_minmax(0,1fr)_auto] overflow-hidden rounded-md border border-border", size === "phone" ? "text-body" : "text-caption")} data-conversation-run-list={rows.length}>
      {rows.map((line, at) => {
        const key = lineKey(line, at);
        return <RunRow key={key} line={line} open={opened === key} onToggle={() => setOpened((now) => (now === key ? null : key))} thoughtMs={line === firstThought ? thoughtMs : null} size={size} onCopy={onCopy} other={other} />;
      })}
    </div>
  );
}

/** A row by its place and its line, since two pages of one record may give two calls one id. */
const lineKey = (line: ThreadLine, at: number): string => `${at}:${line.kind === "tool" ? line.at : "id" in line ? String(line.id) : ""}`;

/** One row of the list, and what it holds opened under it. */
function RunRow({ line, open, onToggle, thoughtMs, size, onCopy, other }: { line: ThreadLine; open: boolean; onToggle: () => void; thoughtMs: number | null; size: RunListSize; onCopy?: (text: string) => void; other?: (line: ThreadLine) => ReactNode }) {
  const { t } = useInterfaceTranslation();
  const detail = useId();
  const head = rowHead(line, t);
  return (
    <div role="listitem" className="col-span-full grid grid-cols-subgrid border-t border-border first:border-t-0" data-run-row={line.kind === "tool" ? line.toolKind : line.kind} data-run-row-open={open || undefined}>
      <RowButton className={cn("col-span-full grid grid-cols-subgrid items-center gap-x-sm rounded-none px-sm", size === "phone" ? "min-h-(--size-touch-target)" : "h-(--size-control)")} aria-expanded={open} aria-controls={open ? detail : undefined} onClick={onToggle}>
        {head.mark}
        <span className="text-muted-foreground" data-run-row-kind="true">{head.kind}</span>
        <span className={cn("min-w-0 truncate", head.mono ? "font-mono text-subtle-foreground" : "text-muted-foreground")} title={head.subject} data-run-row-subject="true">{head.subject}</span>
        <RowEnd line={line} thoughtMs={thoughtMs} />
      </RowButton>
      {open ? (
        <div id={detail} className="col-span-full flex min-w-0 flex-col gap-sm px-sm pb-sm" data-run-row-detail="true">
          {line.kind === "tool" ? <ToolDetail line={line} onCopy={onCopy} /> : line.kind === "thought" ? <p className="min-w-0 whitespace-pre-wrap break-keep text-muted-foreground">{line.text}</p> : other?.(line)}
        </div>
      ) : null}
    </div>
  );
}

/** A row's mark, kind word and subject: a call by its kind and `callName`, a thought by its first line, a plan by its first step. */
function rowHead(line: ThreadLine, t: ReturnType<typeof useInterfaceTranslation>["t"]): { mark: ReactNode; kind: string; subject: string; mono: boolean } {
  const icon = "size-(--size-icon-sm) shrink-0 text-muted-foreground";
  if (line.kind === "tool") {
    const name = callName(line);
    return { mark: <ToolMarkIcon mark={toolMark(line.toolKind)} />, kind: t(KIND_WORD[line.toolKind]), subject: name.trim().split("\n", 1)[0] ?? "", mono: true };
  }
  if (line.kind === "thought") return { mark: <BrainIcon aria-hidden="true" className={icon} />, kind: t("conversation.kind.thought"), subject: line.text.trim().split("\n", 1)[0] ?? "", mono: false };
  const first = line.kind === "plan" ? line.entries[0]?.content : null;
  return { mark: <ListChecksIcon aria-hidden="true" className={icon} />, kind: t("conversation.kind.plan"), subject: first ?? "", mono: false };
}

/**
 * A row's right end: a call's state as a dot (green done, red failed, grey while it runs or was cut short), with how
 * long it has run while a command runs and no ring, since a ring is the session's state, the working line's; a thought
 * with how long it took where the screen knows it. A call's own length is not in its record, so a finished call says
 * none.
 */
function RowEnd({ line, thoughtMs }: { line: ThreadLine; thoughtMs: number | null }) {
  const { i18n } = useInterfaceTranslation();
  const tool = line.kind === "tool" ? line : null;
  const running = tool !== null && !tool.cut && (tool.status === "in_progress" || tool.status === "pending");
  const clock = useRunningClock(running && tool.toolKind === "execute" ? tool.startedAtMs : null);
  const time = clock ?? (thoughtMs === null ? null : formatElapsed(requireInterfaceLanguage(i18n.language), thoughtMs));
  return (
    <span className="flex shrink-0 items-center gap-xs justify-self-end text-muted-foreground tabular-nums" data-run-row-end={tool ? tool.status : line.kind}>
      {tool === null ? null : <span aria-hidden="true" className={cn("size-(--size-rail-dot) rounded-full", tool.status === "failed" ? "bg-destructive" : tool.status === "completed" ? "bg-success" : "bg-muted-foreground")} data-run-row-dot={tool.status} />}
      {time ? <span data-run-row-time="true">{time}</span> : null}
    </span>
  );
}

/**
 * A call opened: what it ran or worked on whole, with a copy action for a command; why it failed in red with the
 * folder it ran in; what came out, its first [`RESULT_LINES`] lines and `전체 보기` for the rest, unless it is the one
 * line the failure already says; a change's `+n −m` and its lines.
 */
function ToolDetail({ line, onCopy }: { line: ToolLine; onCopy?: (text: string) => void }) {
  const { t } = useInterfaceTranslation();
  const name = callName(line);
  const failed = line.status === "failed";
  const reason = failed ? failedCallReason(line.output) : null;
  const changed = line.diffs.length > 0;
  return (
    <>
      <Section label={t(line.toolKind === "execute" ? "conversation.kind.command" : "conversation.detail.subject")} end={onCopy && line.toolKind === "execute" ? <Button variant="text" size="inline" className="text-micro" onClick={() => onCopy(name)} data-run-row-copy="true">{t("conversation.detail.copy")}</Button> : changed ? <ChangeCounts {...diffCounts(line.diffs)} both /> : null}>
        <Mono>{name}</Mono>
      </Section>
      {failed ? (
        <p className="min-w-0 whitespace-pre-wrap break-keep text-destructive" data-run-row-failure="true">
          {t("desk.thread.tool.failed")}
          {reason ? ` · ${reason}` : null}
          {line.cwd ? <span className="font-mono text-muted-foreground"> · {line.cwd}</span> : null}
        </p>
      ) : null}
      {changed ? <Section label={t("conversation.detail.change")}><DiffBlock line={line} /></Section> : null}
      {line.output && !changed && !(reason && saidWhole(line.output)) ? <Result text={line.output} /> : null}
    </>
  );
}

/** Whether what a call printed is one line of words, which its failure's reason already says whole. */
function saidWhole(output: string): boolean {
  return output.split(/\r?\n/).filter((line) => line.trim() !== "").length === 1;
}

/** A labelled block of a row's detail: its label at the left and an action or a count at the right, then the block. */
function Section({ label, end = null, children }: { label: string; end?: ReactNode; children: ReactNode }) {
  return (
    <div className="flex min-w-0 flex-col gap-xs">
      <p className="flex min-w-0 items-center justify-between gap-sm text-micro text-muted-foreground">
        <span>{label}</span>
        {end}
      </p>
      {children}
    </div>
  );
}

/** Words in mono on the code block's fill, wrapped anywhere, selectable. */
function Mono({ children, className }: { children: ReactNode; className?: string }) {
  return <pre className={cn("min-w-0 whitespace-pre-wrap wrap-anywhere rounded-md bg-code-block px-sm py-xs font-mono text-caption text-subtle-foreground select-text", className)}>{children}</pre>;
}

/** What a call printed, its first [`RESULT_LINES`] lines until `전체 보기` shows the rest. */
function Result({ text }: { text: string }) {
  const { t } = useInterfaceTranslation();
  const [whole, setWhole] = useState(false);
  const lines = text.replace(/\n+$/, "").split("\n");
  const long = lines.length > RESULT_LINES;
  const shown = whole || !long ? lines.join("\n") : lines.slice(0, RESULT_LINES).join("\n");
  return (
    <Section label={t("conversation.detail.result")} end={long ? <Button variant="text" size="inline" className="text-micro" aria-expanded={whole} onClick={() => setWhole(!whole)} data-run-row-whole="true">{t(whole ? "conversation.detail.less" : "conversation.detail.whole")}</Button> : null}>
      <Mono>{shown}</Mono>
    </Section>
  );
}

/** A change's lines, added in green and taken away in red, the same `diffLines` its counts come from. */
function DiffBlock({ line }: { line: ToolLine }) {
  return (
    <Mono>
      {line.diffs.flatMap((diff, at) => diffLines(diff.oldText, diff.newText).map((one, index) => (
        <span key={`${at}:${index}`} className={cn("block", one.sign === "+" ? "text-success" : one.sign === "-" ? "text-destructive" : "")}>{`${one.sign} ${one.text}`}</span>
      )))}
    </Mono>
  );
}

/**
 * A finished run where the answer stands (frame fXcC-a1HGH ②): one muted line over the answer's words, its counts by
 * kind (`생각 18초 · 명령 2개 실행 · 파일 1개 읽음`) and a chevron, no dot and no rule; pressed, its list (`RunList`)
 * opens under it, and pressed again it folds. Without `onToggle` (a session's conversation on the phone, which is sent
 * no command) it is the line alone. `thoughtMs` and `cut` are as `ToolRunLine` takes them.
 */
export function RunTrail({ run, open, onToggle, thoughtMs = null, cut = 0, size = "desktop", onCopy, other }: { run: ToolRun; open: boolean; onToggle?: () => void; thoughtMs?: number | null; cut?: number; size?: RunListSize; onCopy?: (text: string) => void; other?: (line: ThreadLine) => ReactNode }) {
  return (
    <div className={cn("flex min-w-0 flex-col gap-xs", size === "phone" ? "text-body" : "text-caption")} data-conversation-trail={open && onToggle ? "open" : "folded"}>
      <ToolRunLine run={run} open={open} onToggle={onToggle} thoughtMs={thoughtMs} cut={cut} touch={size === "phone"} />
      {open && onToggle ? <RunList lines={run.lines} thoughtMs={thoughtMs} size={size} onCopy={onCopy} other={other} /> : null}
    </div>
  );
}

/**
 * A finished turn's steps folded into one quiet line over its answer (Doop frame dqk_SRhC8M ③, operator 2026-12-18):
 * how long it thought, its calls counted as a run's line counts them, and the asks, letters and sessions it had, each
 * only when there was one (`생각 41초 · 명령 9개 실행 · 질문 1번 ›`); pressed, its steps stand under it on their rail as
 * they did while it worked, all grey, and pressed again they fold. It counts only what the record holds.
 */
export function TrailLine({ summary, open, onToggle, size = "desktop" }: { summary: TrailSummary; open: boolean; onToggle?: () => void; size?: RunListSize }) {
  return (
    <div className={cn("flex min-w-0 flex-col", size === "phone" ? "text-body" : "text-caption")} data-conversation-turn-trail={open ? "open" : "folded"}>
      <ToolRunLine run={{ key: "trail", lines: [], counts: summary.counts, mark: "other" }} open={open} onToggle={onToggle} thoughtMs={summary.thoughtMs} cut={summary.cut} more={summary} touch={size === "phone"} />
    </div>
  );
}
