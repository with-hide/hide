import { ChevronDownIcon, TerminalIcon } from "lucide-react";
import { useState } from "react";
import { AgentRowMark } from "../../AgentRowMark";
import { detailLine, lineParts, lineTone, markTone, sidebarLine } from "../../agentRow";
import { botStarter } from "../../bots";
import { useInterfaceTranslation } from "../../i18n/client";
import { cn } from "../../lib/utils";
import type { AgentRow } from "../../snapshot";
import { AgentRecordTitle } from "../agent-record-title";
import { Elapsed, useElapsed } from "../elapsed";
import { RowLineText } from "../row-line-text";
import { SessionRowBody } from "../session-row";
import { StatusMark } from "../status-mark";
import { SubagentLine, SubagentMoreLine, subagentWords } from "../subagent-row";
import { useEscapeLayer } from "../ui/layer";
import { RowButton } from "../ui/row-button";
import { FoldButton, TrayRule } from "./thread-asks";
import type { RunningItem, RunningWork } from "./running-work";

// A session's row stands about two of the sidebar's lines tall, a subagent's one; the list is about four rows tall and scrolls past that.
const LIST_HEIGHT = "max-h-[calc(var(--size-sidebar-line)*7)]";

/**
 * What a session still runs, in the input box's tray (Doop page `입력칸 위 · 도는 서브에이전트·백그라운드`, candidate
 * A, frames ② ③ ⑥): folded, one line of the breathing working dot, `도는 중`, `세션 n · 서브에이전트 n · 백그라운드 n`
 * (a kind with none left out), how long the oldest has run and `⌄`; unfolded under a head of `도는 중 N` and `접기 ⌃`,
 * one row each in the sidebar's own shapes (`RunningRow`), the sessions it started first and the rest oldest first, in a
 * list about four rows tall that scrolls inside, so the box below never moves; Esc folds it. The ones the core counts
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
            <RunningRow item={item} lit={lit === item.id} onPress={item.kind === "session" ? () => onOpen(item) : canGo(item) ? () => onGo(item) : null} />
          </li>
        ))}
        {unnamed.subagent > 0 ? (
          <li className="min-w-0" data-running-more="subagent">
            <TrayRule />
            <SubagentMoreLine count={unnamed.subagent} listed={work.subagents - unnamed.subagent} className="px-md" />
          </li>
        ) : null}
        {(["session", "background"] as const).filter((kind) => unnamed[kind] > 0).map((kind) => (
          <li key={kind} className="min-w-0" data-running-more={kind}>
            <TrayRule />
            <SubagentLine row={{ id: `more:${kind}`, task: t("desk.running.more", { count: unnamed[kind] }) }} mark={kind === "background" ? <BackgroundMark /> : <StatusMark mark="going" />} className="px-md" />
          </li>
        ))}
      </ol>
    </div>
  );
}

/** A background job's mark in a subagent line's mark slot: the shell prompt, as small as the subagent's dot stands. */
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
 * lists it under its agent, a background job in that same line with its command as the task. A press opens a
 * session, or goes to where the rest started, when it can.
 */
function RunningRow({ item, lit, onPress }: { item: RunningItem; lit: boolean; onPress: (() => void) | null }) {
  const { t } = useInterfaceTranslation();
  const body = item.kind === "session" ? <SessionLine child={item.child} />
    : <SubagentLine row={item.subagent} mark={item.kind === "background" ? <BackgroundMark /> : undefined} className="min-w-0 flex-1" />;
  const said = item.kind === "session" ? item.child.identity_label : subagentWords(t, item.subagent);
  const marks = { "data-running-row": item.id, "data-running-kind": item.kind, "data-lit": lit ? "true" : undefined };
  return onPress ? (
    <RowButton className={cn("rounded-none px-md py-0", lit && "bg-accent")} aria-label={t(item.kind === "session" ? "desk.running.open" : "desk.running.go", { work: said })} onClick={onPress} {...marks}>
      {body}
    </RowButton>
  ) : (
    <div className={cn("flex min-w-0 px-md", lit && "bg-accent")} {...marks}>{body}</div>
  );
}

/** A child session's row as the sidebar draws it in the project tree, where the rows above already say the project. */
function SessionLine({ child }: { child: AgentRow }) {
  const { t } = useInterfaceTranslation();
  const line = detailLine(child, sidebarLine(child, { lookChip: true }));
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
      detail={line ? <RowLineText aria-hidden="true" parts={lineParts(t, child, line)} className={cn("flex-1", lineTone(line, child))} /> : null}
    />
  );
}

/** How long the oldest has run: `5분째`. */
function RunFor({ since }: { since: number | null }) {
  const { t } = useInterfaceTranslation();
  const elapsed = useElapsed(since);
  return elapsed === null ? null : <span className="shrink-0 text-caption text-muted-foreground" data-running-for="true">{t("desk.running.for", { time: elapsed })}</span>;
}
