import { BotIcon, ChevronDownIcon, SquareTerminalIcon } from "lucide-react";
import { useState } from "react";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import { ToolMarkIcon } from "../conversation/tool-lines";
import { useElapsed } from "../elapsed";
import { StatusMark } from "../status-mark";
import { useEscapeLayer } from "../ui/layer";
import { RowButton } from "../ui/row-button";
import { FoldButton, TrayRule } from "./thread-asks";
import type { RunningItem, RunningWork } from "./running-work";

// One row is one line with room above and below over its inset hairline; the list is four rows tall and scrolls past that.
const LIST_HEIGHT = "max-h-[calc((1lh+var(--spacing-sm)*2+var(--size-hairline))*4)]";

/**
 * What a session still runs, in the input box's tray (Doop page `입력칸 위 · 도는 서브에이전트·백그라운드`, candidate
 * A, frames ② ③ ⑥): folded, one line of the breathing working dot, `도는 중`, `세션 n · 서브에이전트 n · 백그라운드 n`
 * (a kind with none left out), how long the oldest has run and `⌄`; unfolded under a head of `도는 중 N` and `접기 ⌃`,
 * one row each, the sessions it started first and the rest oldest first, the kind's icon and word, a session's name,
 * agent and what it does now, a subagent's kind and task or a background job's command or description, and its time,
 * in a list four rows tall that scrolls inside, so the box below never moves; Esc folds it. The ones the core counts
 * but does not name close the list as `외 N개`. A session's row opens that session (`onOpen`), as its chip does; any
 * other row whose start the conversation can go to is a press (`onGo`), bringing that place to the middle as a `확인할
 * 것` row brings its message; `lit` is the one gone to now, and a row `canGo` refuses is plain. It stands in the
 * `확인할 것` tray (`ThreadAsks`' `running`), under the questions when there are some, and is gone once nothing runs
 * (`runningWork` null).
 */
export function RunningTray({ work, onGo, onOpen, canGo, lit = null }: {
  work: RunningWork;
  onGo: (item: RunningItem) => void;
  /** Opens a session row's session, as its chip does. */
  onOpen: (item: RunningItem) => void;
  /** Whether a row's start can be gone to (its place found, or not known until the pages before are read). */
  canGo: (item: RunningItem) => boolean;
  lit?: string | null;
}) {
  const { t } = useInterfaceTranslation();
  const [open, setOpen] = useState(false);
  useEscapeLayer(open, () => setOpen(false));
  const total = work.sessions + work.subagents + work.background;
  const counts = [
    work.sessions > 0 ? t("desk.running.sessions", { count: work.sessions }) : null,
    work.subagents > 0 ? t("desk.running.subagents", { count: work.subagents }) : null,
    work.background > 0 ? t("desk.running.background", { count: work.background }) : null,
  ].filter((part): part is string => part !== null).join(" · ");
  const unnamed = {
    session: Math.max(0, work.sessions - work.items.filter((item) => item.kind === "session").length),
    subagent: Math.max(0, work.subagents - work.items.filter((item) => item.kind === "subagent").length),
    background: Math.max(0, work.background - work.items.filter((item) => item.kind === "background").length),
  };
  if (!open) {
    return (
      <RowButton className="gap-xs rounded-none px-md py-sm" aria-expanded={false} onClick={() => setOpen(true)} data-running-tray="folded" data-running-sessions={work.sessions} data-running-subagents={work.subagents} data-running-background={work.background}>
        <span className="flex h-[1lh] shrink-0 items-center"><StatusMark mark="going" /></span>
        <span className="shrink-0 font-semibold text-foreground">{t("desk.running.lead")}</span>
        <span className="min-w-0 flex-1 truncate text-muted-foreground" data-running-counts="true">{counts}</span>
        <RunFor since={work.since} />
        <ChevronDownIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-muted-foreground" />
      </RowButton>
    );
  }
  return (
    <div className="flex min-w-0 flex-col" data-running-tray="open" data-running-sessions={work.sessions} data-running-subagents={work.subagents} data-running-background={work.background}>
      <div className="flex min-h-(--size-control-compact) min-w-0 items-center gap-xs pl-md pr-xs">
        <StatusMark mark="going" />
        <span className="min-w-0 flex-1 font-semibold text-foreground">{t("desk.running.count", { count: total })}</span>
        <FoldButton open onClick={() => setOpen(false)} label={t("paneTurn.fold")} data-running-tray-fold="true" />
      </div>
      <ol className={cn("min-w-0 overflow-y-auto", LIST_HEIGHT)} data-running-list={work.items.length}>
        {work.items.map((item) => (
          <li key={item.id} className="min-w-0">
            <TrayRule />
            <RunningRow item={item} lit={lit === item.id} onPress={item.kind === "session" ? (item.pane ? () => onOpen(item) : null) : canGo(item) ? () => onGo(item) : null} />
          </li>
        ))}
        {(["session", "subagent", "background"] as const).filter((kind) => unnamed[kind] > 0).map((kind) => (
          <li key={kind} className="min-w-0" data-running-more={kind}>
            <TrayRule />
            <div className="flex min-w-0 items-center gap-xs px-md py-sm text-muted-foreground">
              <KindIcon kind={kind} />
              <span className="shrink-0">{kindWord(t, kind)}</span>
              <span className="min-w-0 truncate">{t("desk.running.more", { count: unnamed[kind] })}</span>
            </div>
          </li>
        ))}
      </ol>
    </div>
  );
}

type T = ReturnType<typeof useInterfaceTranslation>["t"];

function kindWord(t: T, kind: RunningItem["kind"]): string {
  return kind === "session" ? t("desk.running.session") : kind === "subagent" ? t("desk.running.subagent") : t("desk.running.backgroundWord");
}

/** A session's terminal, a subagent's robot, as where it ended draws it (`BackgroundEndLine`), or a command's mark. */
function KindIcon({ kind }: { kind: RunningItem["kind"] }) {
  if (kind === "session") return <SquareTerminalIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-muted-foreground" data-running-mark="session" />;
  return kind === "subagent" ? <BotIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-muted-foreground" data-running-mark="subagent" /> : <ToolMarkIcon mark="command" />;
}

/** One running piece of work: its kind, its name and what it does, its time; a press opens a session, or goes to where the rest started, when it can. */
function RunningRow({ item, lit, onPress }: { item: RunningItem; lit: boolean; onPress: (() => void) | null }) {
  const { t } = useInterfaceTranslation();
  const said = [item.name, item.words].filter(Boolean).join(" · ");
  // A session's agent and what it does now read as one line after its name (`Codex · 명령 실행 중`).
  const words = item.kind === "session" ? [item.agent, item.words].filter(Boolean).join(" · ") || null : item.words;
  const body = (
    <>
      <KindIcon kind={item.kind} />
      <span className="shrink-0 text-subtle-foreground">{kindWord(t, item.kind)}</span>
      {item.name ? <span className="max-w-1/3 shrink-0 truncate font-medium text-foreground">{item.name}</span> : null}
      {words ? <span className={cn("min-w-0 flex-1 truncate", item.command ? "font-mono text-foreground" : "text-muted-foreground")} title={words}>{item.command ? words.trim().split("\n", 1)[0] : words}</span> : <span className="flex-1" />}
      <RunAge since={item.since} />
    </>
  );
  const marks = { "data-running-row": item.id, "data-running-kind": item.kind, "data-lit": lit ? "true" : undefined };
  return onPress ? (
    <RowButton className={cn("gap-xs rounded-none px-md py-sm", lit && "bg-accent")} aria-label={t(item.kind === "session" ? "desk.running.open" : "desk.running.go", { work: said || kindWord(t, item.kind) })} onClick={onPress} {...marks}>
      {body}
    </RowButton>
  ) : (
    <div className={cn("flex min-w-0 items-center gap-xs px-md py-sm", lit && "bg-accent")} {...marks}>{body}</div>
  );
}

/** How long the oldest has run: `5분째`. */
function RunFor({ since }: { since: number | null }) {
  const { t } = useInterfaceTranslation();
  const elapsed = useElapsed(since);
  return elapsed === null ? null : <span className="shrink-0 text-caption text-muted-foreground" data-running-for="true">{t("desk.running.for", { time: elapsed })}</span>;
}

/** How long one has run: `2분`. */
function RunAge({ since }: { since: number | null }) {
  const elapsed = useElapsed(since);
  return elapsed === null ? null : <span className="shrink-0 text-caption text-muted-foreground" data-running-age="true">{elapsed}</span>;
}
