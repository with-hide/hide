// A conversation's tools (mockup v3 sections 1, 2, 4): one gray line per run with its counts by kind, the run's lines
// opened under it, and the call still running under the owl. Every mark is a gray icon of its kind; color is only a
// failure's red and the changed lines' green and red. Plain values in, no screen state: the phone draws them too.

import { ChevronDownIcon, ChevronRightIcon, CircleHelpIcon, FilePenIcon, FileSearchIcon, GlobeIcon, SquareTerminalIcon, WrenchIcon, type LucideIcon } from "lucide-react";
import type { ReactNode } from "react";
import { callName, type AcpContentBlock } from "../../desk";
import { useInterfaceTranslation } from "../../i18n/translator";
import { requireInterfaceLanguage } from "../../i18n/locale";
import { cn } from "../../lib/utils";
import { formatElapsed, useRunningClock } from "../elapsed";
import { Button } from "../ui/button";
import { PHASE_WORDS } from "../desk/working-line";
import { diffCounts } from "./diff";
import { toolMark, toolPhase, type RunCounts, type ToolLine, type ToolMark, type ToolRun } from "./rows";

const MARK_ICON: Record<ToolMark, LucideIcon> = {
  command: SquareTerminalIcon,
  edit: FilePenIcon,
  read: FileSearchIcon,
  web: GlobeIcon,
  question: CircleHelpIcon,
  other: WrenchIcon,
};

/** A tool's kind as its gray icon: 명령, 파일 고침, 읽기·찾기, 웹, 질문, and every other call. */
export function ToolMarkIcon({ mark, className }: { mark: ToolMark; className?: string }) {
  const Icon = MARK_ICON[mark];
  return <Icon aria-hidden="true" className={cn("size-(--size-icon-sm) shrink-0 text-muted-foreground", className)} data-tool-mark={mark} />;
}

/** Lines added and taken away, `+n` in green and `−n` in red; a side with none is left out unless `both`. */
export function ChangeCounts({ added, removed, both = false }: { added: number; removed: number; both?: boolean }) {
  return (
    <span className="shrink-0 font-mono text-micro" data-tool-change={`${added}:${removed}`}>
      {added || both ? <span className="text-success">+{added}</span> : null}
      {(added || both) && (removed || both) ? " " : null}
      {removed || both ? <span className="text-destructive">−{removed}</span> : null}
    </span>
  );
}

/**
 * A run's counts in words, in the order the gray line says them: thought (with how long, when the screen knows it),
 * commands, failures, reads, searches, web, changes, other tools, and the earlier lines a cap left out; `tail` follows
 * the last one.
 */
function RunWords({ counts, thoughtMs, cut, tail = null }: { counts: RunCounts; thoughtMs: number | null; cut: number; tail?: ReactNode }) {
  const { t, i18n } = useInterfaceTranslation();
  const parts: ReactNode[] = [];
  if (thoughtMs !== null) parts.push(<span key="thoughts" data-tool-thought-ms={thoughtMs}>{t("conversation.run.thoughtFor", { time: formatElapsed(requireInterfaceLanguage(i18n.language), thoughtMs) })}</span>);
  else if (counts.thoughts) parts.push(<span key="thoughts">{t("conversation.run.thoughts")}</span>);
  if (counts.commands) parts.push(<span key="commands">{t("conversation.run.commands", { count: counts.commands })}</span>);
  if (counts.failed) parts.push(<span key="failed" className="text-destructive" data-tool-failed={counts.failed}>{t("conversation.run.failed", { count: counts.failed })}</span>);
  if (counts.read) parts.push(<span key="read">{t("conversation.run.read", { count: counts.read })}</span>);
  if (counts.searched) parts.push(<span key="searched">{t("conversation.run.searched", { count: counts.searched })}</span>);
  if (counts.fetched) parts.push(<span key="fetched">{t("conversation.run.fetched", { count: counts.fetched })}</span>);
  if (counts.edited) {
    parts.push(
      <span key="edited" className="inline-flex items-center gap-xxs">
        {t("conversation.run.edited", { count: counts.edited })}
        {counts.added || counts.removed ? <ChangeCounts added={counts.added} removed={counts.removed} /> : null}
      </span>,
    );
  }
  if (counts.other) parts.push(<span key="other">{t("conversation.run.other", { count: counts.other })}</span>);
  if (parts.length === 0) parts.push(<span key="work">{t("conversation.run.work")}</span>);
  if (cut > 0) parts.push(<span key="cut" data-tool-cut={cut}>{t("conversation.run.cut", { count: cut })}</span>);
  // The counts are what the line says, so a narrow column wraps them, between two counts only, and never cuts one.
  return (
    <span className="min-w-0 text-left">
      {parts.flatMap((part, at) => {
        const last = at === parts.length - 1;
        const count = <span key={at} className="whitespace-nowrap">{part}{last ? tail : <span aria-hidden="true"> ·</span>}</span>;
        return last ? [count] : [count, " "];
      })}
    </span>
  );
}

/**
 * A run of tools between two pieces of the agent's words, as one gray line (mockup v3 section 2): its mark, its counts
 * by kind (`명령 10개 실행 · 1개 실패 · 파일 2개 읽음 · 파일 1개 고침 +182 −0`) and a chevron, right while folded and down
 * while its lines stand open under it. Pressing it opens or folds them in place. Without `onToggle` (the phone, whose
 * runs never open) it is the same mark and words alone, with no button and no chevron. `thoughtMs`, when the screen
 * knows how long the agent thought before the run (Desk's turn, mockup v3 section 8), says `생각 1분 40초` in the bare
 * 생각's place; `cut` is how many earlier lines a cap left out of the record, said last (`앞 3개 빠짐`).
 */
/** A gray line's mark, held to its first line when the counts wrap. */
function RunMark({ mark }: { mark: ToolMark }) {
  return <span className="flex h-lh shrink-0 items-center"><ToolMarkIcon mark={mark} /></span>;
}

export function ToolRunLine({ run, open, onToggle, thoughtMs = null, cut = 0 }: { run: ToolRun; open: boolean; onToggle?: () => void; thoughtMs?: number | null; cut?: number }) {
  if (!onToggle) {
    return (
      <p className="flex max-w-full min-w-0 items-start gap-xs self-start text-body text-muted-foreground" data-conversation-run="still">
        <RunMark mark={run.mark} />
        <RunWords counts={run.counts} thoughtMs={thoughtMs} cut={cut} />
      </p>
    );
  }
  const Chevron = open ? ChevronDownIcon : ChevronRightIcon;
  return (
    <Button variant="text" size="inline" className="max-w-full min-w-0 items-start self-start gap-xs whitespace-normal text-body text-muted-foreground hover:text-foreground" aria-expanded={open} data-conversation-run={open ? "open" : "folded"} onClick={onToggle}>
      <RunMark mark={run.mark} />
      <RunWords counts={run.counts} thoughtMs={thoughtMs} cut={cut} tail={<Chevron aria-hidden="true" className="ml-xs inline size-(--size-icon-sm) align-middle" />} />
    </Button>
  );
}

/**
 * A call's head (B25): its kind's mark, its one-line name (`callName`: a command as the command itself, a search with
 * its term; its first line when `firstLine`), `+n −m` after an edit, `실행 중` with how long it has run while a command
 * runs, and `실패` after it failed. `kindOnly` names the call by what its kind does (`명령 실행 중`) in place of its name
 * and running word, for a reader that is sent no name: the phone, whose calls carry only their kind (docs/ui-behavior/phone-app.md).
 */
export function ToolHead({ line, firstLine = false, kindOnly = false }: { line: ToolLine; firstLine?: boolean; kindOnly?: boolean }) {
  const { t } = useInterfaceTranslation();
  const { added, removed } = diffCounts(line.diffs);
  const title = kindOnly ? t(PHASE_WORDS[toolPhase(line.toolKind)]) : callName(line);
  const shown = firstLine ? (title.trim().split("\n", 1)[0] ?? "") : title;
  const running = line.status === "in_progress" || line.status === "pending";
  const clock = useRunningClock(running && line.toolKind === "execute" ? line.startedAtMs : null);
  const runningWords = kindOnly ? clock : clock ? `${t("desk.thread.tool.running")} ${clock}` : t("desk.thread.tool.running");
  return (
    <p className="flex min-w-0 items-center gap-xs text-caption text-muted-foreground" data-tool-name={kindOnly ? "kind" : "call"}>
      <ToolMarkIcon mark={toolMark(line.toolKind)} />
      <span className={cn("min-w-0 truncate text-subtle-foreground", !kindOnly && "font-mono")} title={title}>{shown}</span>
      {line.diffs.length ? <ChangeCounts added={added} removed={removed} both /> : null}
      {running && runningWords ? <span className="shrink-0 text-micro" data-desk-tool-clock={clock ?? undefined}>{runningWords}</span> : null}
      {line.status === "failed" ? <span className="shrink-0 text-micro text-destructive">{t("desk.thread.tool.failed")}</span> : null}
    </p>
  );
}

/** An image the session saw or made, from its bytes; a cut image keeps only its place. */
export function ThreadImage({ block }: { block: AcpContentBlock }) {
  const { t } = useInterfaceTranslation();
  if (block.type !== "image" || !block.data) return null;
  return <img src={`data:${block.mimeType};base64,${block.data}`} alt={t("desk.thread.image")} className="max-h-(--size-overview-graph-root-height) max-w-full rounded-sm border border-border object-contain" data-desk-thread-image="true" />;
}

/**
 * A call of an opened run (B25, mockup v3 section 4): its head line alone, as a terminal lists what ran; what came
 * out and the file's change stay in the session's terminal and its View.
 */
export function ToolLineView({ line }: { line: ToolLine }) {
  return (
    <div className="min-w-0" data-desk-thread-line="tool" data-tool-status={line.status}>
      <ToolHead line={line} />
    </div>
  );
}

/** A thought of an opened run: the word 생각 and its first two lines, the whole on hover. */
export function ThoughtLineView({ text }: { text: string }) {
  const { t } = useInterfaceTranslation();
  return <p className="line-clamp-2 min-w-0 whitespace-pre-wrap text-caption text-muted-foreground" title={text} data-desk-thread-line="thought">{t("desk.thread.thought")} · {text}</p>;
}

/**
 * The call the session runs now, one live line right under the owl (mockup v3 section 1): its head's first line,
 * never what came out, set in from the owl so it reads as what the owl does; `kindOnly` as `ToolHead` takes it.
 */
export function LiveToolLine({ line, kindOnly = false }: { line: ToolLine; kindOnly?: boolean }) {
  return (
    <div className="min-w-0 pl-(--size-working-owl) ml-xs" data-conversation-live={line.id}>
      <ToolHead line={line} firstLine kindOnly={kindOnly} />
    </div>
  );
}
