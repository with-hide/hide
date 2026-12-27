// A conversation's tools (mockup v3 sections 1, 2, 4; frame fXcC-a1HGH, operator 2026-12-18): one quiet line per run
// with its counts by kind, which `RunTrail` opens into its list (`run-list.tsx`), the call still running beside
// the working line's word, and the line where background work ended. Every mark is a gray icon of its kind; color is only a
// failure's red and the changed lines' green and red. Plain values in, no screen state: the phone draws them too.

import { BotIcon, ChevronDownIcon, ChevronRightIcon, CircleHelpIcon, ClockIcon, FilePenIcon, FileSearchIcon, GlobeIcon, SquareTerminalIcon, WrenchIcon, type LucideIcon } from "lucide-react";
import type { ReactNode } from "react";
import { useInterfaceTranslation } from "../../i18n/translator";
import { requireInterfaceLanguage } from "../../i18n/locale";
import { cn } from "../../lib/utils";
import { formatElapsed, formatLength } from "../elapsed";
import { Button } from "../ui/button";
import { LeadMark } from "./lead-mark";
import { type BackgroundLine, type RunCounts, type ToolLine, type ToolMark, type ToolRun } from "./rows";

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

/** That the agent thought, with how long when the screen knows it (`생각 1분 40초`), else the bare word (`생각`). */
export function ThoughtWords({ thoughtMs }: { thoughtMs: number | null }) {
  const { t, i18n } = useInterfaceTranslation();
  if (thoughtMs === null) return <span>{t("conversation.run.thoughts")}</span>;
  return <span data-tool-thought-ms={thoughtMs}>{t("conversation.run.thoughtFor", { time: formatElapsed(requireInterfaceLanguage(i18n.language), thoughtMs) })}</span>;
}

/**
 * A run's counts in words, in the order the gray line says them: thought (with how long, when the screen knows it),
 * commands, failures, reads, searches, web, changes, other tools, and the earlier lines a cap left out; `tail` follows
 * the last one.
 */
/** What a finished turn's line counts beside its calls, each said only when there was one (`TrailSummary`). */
export type TurnMore = { asks: number; letters: number; sessions: number };

function RunWords({ counts, thoughtMs, cut, more = null, tail = null }: { counts: RunCounts; thoughtMs: number | null; cut: number; more?: TurnMore | null; tail?: ReactNode }) {
  const { t } = useInterfaceTranslation();
  const parts: ReactNode[] = [];
  if (thoughtMs !== null || counts.thoughts) parts.push(<ThoughtWords key="thoughts" thoughtMs={thoughtMs} />);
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
  if (more?.asks) parts.push(<span key="asks" data-tool-asks={more.asks}>{t("conversation.run.asks", { count: more.asks })}</span>);
  if (more?.letters) parts.push(<span key="letters">{t("conversation.run.letters", { count: more.letters })}</span>);
  if (more?.sessions) parts.push(<span key="sessions">{t("conversation.run.sessions", { count: more.sessions })}</span>);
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
 * A run of tools between two pieces of the agent's words, as one quiet line (frame fXcC-a1HGH ②): its counts by kind
 * (`명령 10개 실행 · 1개 실패 · 파일 2개 읽음 · 파일 1개 고침 +182 −0`) and a chevron, right while folded and down while
 * its list stands open under it (`RunTrail`), in the text size of what it stands in, with no mark, dot or rule. Pressing
 * it opens or folds the list in place. Without `onToggle` (a session's conversation on the phone, whose runs never open)
 * it is the words alone, with no button and no chevron. `thoughtMs`, when the screen knows how long the agent thought
 * before the run (Desk's turn, mockup v3 section 8), says `생각 1분 40초` in the bare 생각's place; `cut` is how many
 * earlier lines a cap left out of the record, said last (`앞 3개 빠짐`).
 */
export function ToolRunLine({ run, open, onToggle, thoughtMs = null, cut = 0, more = null, touch = false }: { run: ToolRun; open: boolean; onToggle?: () => void; thoughtMs?: number | null; cut?: number; /** A finished turn's line's other counts (`TrailLine`). */ more?: TurnMore | null; /** On the phone, its press is a finger's height. */ touch?: boolean }) {
  if (!onToggle) {
    return (
      <p className="flex max-w-full min-w-0 items-baseline gap-xs self-start text-muted-foreground" data-conversation-run="still">
        <RunWords counts={run.counts} thoughtMs={thoughtMs} cut={cut} more={more} />
      </p>
    );
  }
  const Chevron = open ? ChevronDownIcon : ChevronRightIcon;
  return (
    <Button variant="text" size="inline" className={cn("max-w-full min-w-0 items-baseline self-start gap-xs whitespace-normal text-muted-foreground hover:text-foreground", touch && "min-h-(--size-touch-target) items-center")} aria-expanded={open} data-conversation-run={open ? "open" : "folded"} onClick={onToggle}>
      <RunWords counts={run.counts} thoughtMs={thoughtMs} cut={cut} more={more} tail={<Chevron aria-hidden="true" className="ml-xs inline size-(--size-icon-sm) align-middle" />} />
    </Button>
  );
}

/** An image the session saw or made, drawn from its address (`threadImageSource`); with `onOpen` a press opens it large. */
export function ThreadImage({ src, onOpen }: { src: string; onOpen?: () => void }) {
  const { t } = useInterfaceTranslation();
  const image = <img src={src} alt={t("desk.thread.image")} className="max-h-(--size-overview-graph-root-height) max-w-full rounded-sm border border-border object-contain" data-desk-thread-image="true" />;
  if (!onOpen) return image;
  return <Button variant="text" size="inline" className="max-w-full cursor-zoom-in rounded-sm" aria-label={t("desk.thread.imageOpen", { name: t("desk.thread.image") })} onClick={onOpen} data-desk-thread-image-open="true">{image}</Button>;
}

/** What an opened background end's line says, set in under it on a thin rule. */
function LineDetail({ children, ...marks }: { children: ReactNode } & Record<`data-${string}`, string>) {
  return <div className="mt-xs ml-xxs flex min-w-0 flex-col gap-xs border-l border-border pl-sm" {...marks}>{children}</div>;
}

/**
 * The call the session runs now, in the working line itself, right after its word (`WorkingLine`'s `beside`; operator
 * 2026-12-26, in place of the line under it of frame fXcC-a1HGH ①, whose coming and going moved the conversation at
 * every call): a command as it was typed (its input), or the path of the file it reads, in mono on the code block's
 * fill, its first line cut with `…`, never what came out. It draws only a real command or path: a call whose input or path has not come, any other
 * call and a thought have none, so a tool's own title (`Terminal`, `Read`) never stands in for a command (operator
 * 2026-12-18); the working line's word says what runs.
 */
export function LiveCall({ line }: { line: ToolLine }) {
  const shown = line.awaitingInput ? null : line.toolKind === "execute" ? line.input : line.toolKind === "read" ? line.subject : null;
  const first = shown?.trim().split("\n", 1)[0]?.trim();
  if (!first) return null;
  return (
    <span className="min-w-0 truncate rounded-xs bg-code-block px-xs font-mono text-subtle-foreground" title={shown!.trim()} data-conversation-live={line.id}>
      {first}
    </span>
  );
}

/**
 * Where background work the session started ended (the background end mockup, option A): its own gray line at the
 * place the record says, right above the words the agent went on with, never counted in a run. A clock for a command
 * or a monitor and a robot for a subagent, then what ended and how (`백그라운드 명령 끝남`, `서브에이전트 끝남`; `실패`
 * alone in red, `멈춤` quiet), its description, how long it ran (`1초 미만` under a second) and a subagent's tool calls when it made any, each only when known.
 * Pressed, it opens in place to the command and its exit code, or to what the subagent handed back, ending in `…` where
 * the thread's text cap cut it. Without `onToggle`
 * (the phone, which is sent a failure's kind and result alone) it is the mark and those words, with no chevron.
 * `lead={false}` leaves its mark out and takes the text size of the line it stands in, as a run's line does (a step on
 * the activity rail).
 */
export function BackgroundEndLine({ line, open, onToggle, lead = true }: { line: BackgroundLine; open: boolean; onToggle?: () => void; lead?: boolean }) {
  const { t, i18n } = useInterfaceTranslation();
  const { end } = line;
  const Icon = end.kind === "subagent" ? BotIcon : ClockIcon;
  const tail = [
    line.durationMs === null ? null : line.durationMs < 1000 ? t("conversation.background.underSecond") : formatLength(requireInterfaceLanguage(i18n.language), line.durationMs),
    end.tool_uses ? t("conversation.background.toolUses", { count: end.tool_uses }) : null,
  ].filter((part): part is string => part !== null);
  const body = end.kind === "subagent" ? (line.output ? [line.cut ? `${line.output}…` : line.output] : []) : [line.command, end.exit_code === undefined ? null : t("conversation.background.exitCode", { code: end.exit_code })].filter((part): part is string => part !== null);
  const opens = onToggle !== undefined && body.length > 0;
  const Chevron = open ? ChevronDownIcon : ChevronRightIcon;
  const words = (
    <>
      {lead ? <LeadMark><Icon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-muted-foreground" data-background-mark={end.kind} /></LeadMark> : null}
      <span className="shrink-0 whitespace-nowrap">
        {t(`conversation.background.${end.kind}`)} <span className={cn(end.result === "failed" && "text-destructive")} data-background-result={end.result}>{t(`conversation.background.${end.result}`)}</span>
      </span>
      {end.description ? <span className="min-w-0 truncate" title={end.description}><span aria-hidden="true">· </span>{end.description}</span> : null}
      {tail.length ? <span className="shrink-0 whitespace-nowrap"><span aria-hidden="true">· </span>{tail.join(" · ")}</span> : null}
      {opens ? <LeadMark><Chevron aria-hidden="true" className="size-(--size-icon-sm) shrink-0" /></LeadMark> : null}
    </>
  );
  return (
    <div className="flex min-w-0 flex-col" data-conversation-background={end.kind} data-background-call={end.call}>
      {opens ? (
        <Button variant="text" size="inline" className={cn("max-w-full min-w-0 items-baseline self-start gap-xs text-muted-foreground hover:text-foreground", lead && "text-body")} aria-expanded={open} data-conversation-background-line={open ? "open" : "folded"} onClick={onToggle}>
          {words}
        </Button>
      ) : (
        <p className={cn("flex max-w-full min-w-0 items-baseline gap-xs self-start text-muted-foreground", lead && "text-body")} data-conversation-background-line="still">{words}</p>
      )}
      {opens && open ? (
        <LineDetail data-background-body="true">
          {end.kind === "subagent" ? (
            <p className="min-w-0 whitespace-pre-wrap break-keep text-caption text-muted-foreground">{line.output}</p>
          ) : (
            <>
              {line.command ? (
                <p className="flex min-w-0 items-center gap-xs text-caption text-muted-foreground">
                  <ToolMarkIcon mark="command" />
                  <span className="min-w-0 truncate font-mono text-subtle-foreground" title={line.command}>{line.command.trim().split("\n", 1)[0]}</span>
                </p>
              ) : null}
              {end.exit_code === undefined ? null : <p className={cn("text-caption", end.result === "failed" ? "text-destructive" : "text-muted-foreground")} data-background-exit={end.exit_code}>{t("conversation.background.exitCode", { code: end.exit_code })}</p>}
            </>
          )}
        </LineDetail>
      ) : null}
    </div>
  );
}
