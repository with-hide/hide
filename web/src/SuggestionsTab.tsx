import { ThreadSourceChip } from "./PaneThreadChip";
import { CheckIcon, ChevronRightIcon, FileTextIcon } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import type { Actions } from "./actions";
import { AgentLogo } from "./components/agent-logo";
import { Elapsed } from "./components/elapsed";
import { StatusMark } from "./components/status-mark";
import { BrandOwl } from "./components/brand-owl";
import { HideAiExplainer } from "./components/hide-ai-explainer";
import { Badge } from "./components/ui/badge";
import { Button } from "./components/ui/button";
import { useInterfaceTranslation } from "./i18n/client";
import { requireInterfaceLanguage } from "./i18n/locale";
import { cn } from "./lib/utils";
import { sourceTime } from "./memoryList";
import { lineParts, sidebarLine } from "./agentRow";
import { BranchFileDiff } from "./BranchCard";
import { allAgents } from "./paneAgents";
import { pullName, servesSuggestions, useProjectHost } from "./codeHost";
import { catalogWorkspaces, type AgentRow, type ChangeRequestRef, type RowMark, type ProjectSuggestions, type SuggestionBranch, type SuggestionEvidence, type SuggestionPlan, type SuggestionRow } from "./snapshot";
import { suggestionSteps } from "./hideAiSteps";
import { useShellStore } from "./store";
import { applyOffer, appliedSummary, attemptLine, fileName, localLine, offered, suggestionGroups, suggestionMark, suggestionProblem, suggestionReason, suggestionTitle, type BranchChoice, type SuggestionMark } from "./suggestionList";
import { useUiStore } from "./ui";
import { RowOverlayButton, RowButton } from "./components/ui/row-button";

/**
 * The Hide AI tool's 제안 tab (PRD hide-ai-suggestions D-05..D-07, D-37,
 * D-44, B10-B18): one line for the tab's state, then the first suggestion that
 * waits as a card (operator decision 2026-12-29), any other under 고를 것 and
 * 반영 중, and the folded 반영됨, each as the core sent it. A row opens in place to its
 * fix and evidence; every press is one `suggestion_action` and the core
 * moves the row. The open row's evidence is read again masked while it is
 * open (PRD memory-self-improve B7), and the Hide global instruction shows
 * only when sessions are not given it (B5).
 */
export function SuggestionsTab({ project, actions }: { project: ProjectSuggestions; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const waiting = suggestionGroups(project.rows);
  // One at a time: the first that waits, in the core's order, is the card; what is open beside it stays a row.
  const lead = waiting.choose[0] ?? waiting.applying[0] ?? null;
  const groups = { ...waiting, choose: waiting.choose.filter((row) => row !== lead), applying: waiting.applying.filter((row) => row !== lead) };
  const [folded, setFolded] = useState(true);
  const applied = appliedSummary(groups.applied);
  const line = statusLine(project);
  const open = useUiStore((state) => state.openSuggestion);
  const workspace = project.workspace_id;
  useEffect(() => {
    if (!open) return;
    actions.suggestionEvidence(workspace, open);
    return () => actions.suggestionEvidence(workspace, null);
  }, [actions, workspace, open]);
  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-auto px-md pb-lg" data-suggestions={project.status}>
      <GlobalInstruction project={project} actions={actions} />
      {project.status === "none_today" && !lead ? (
        <div className="flex min-h-0 flex-1 flex-col items-center justify-center gap-xs py-lg text-center" data-suggestions-status={project.status}>
          <BrandOwl pose="ai" className="size-(--size-owl-intro)" />
          <span className="break-keep text-body font-medium text-foreground">{t("suggestions.status.noneToday")}</span>
          <span className="break-keep text-caption text-muted-foreground">{t("suggestions.status.noneTodayNote")}</span>
        </div>
      ) : null}
      {line ? (
        <HideAiExplainer title={t(line)} steps={suggestionSteps(t)} data-suggestions-status={project.status}>
          {project.status === "off" ? (
            <Button size="sm" variant="outline" className="self-start" onClick={() => actions.suggestionSettings(project.workspace_id, { suggestions_enabled: true })} data-suggestions-turn-on="true">
              {t("suggestions.turnOn")}
            </Button>
          ) : null}
        </HideAiExplainer>
      ) : null}
      {project.status === "off" ? null : (
        <>
          {lead ? <Card key={lead.id} row={lead} project={project} actions={actions} /> : null}
          <Group name={t("suggestions.group.choose")} rows={groups.choose} project={project} actions={actions} kind="choose" />
          <Group name={t("suggestions.group.applying")} rows={groups.applying} project={project} actions={actions} kind="applying" />
          {applied.count > 0 ? (
            <section className="mt-auto flex min-w-0 flex-col border-t border-border" data-suggestions-group="applied">
              <Button variant="text" size="inline" aria-expanded={!folded} className="gap-xs self-start py-sm text-caption" onClick={() => setFolded(!folded)} data-suggestions-fold={applied.count}>
                <ChevronRightIcon aria-hidden="true" className={cn("size-(--size-icon-sm)", !folded && "rotate-90")} />
                <span>{t("suggestions.group.applied")} {applied.count}</span>
                {applied.effective > 0 ? <span className="text-muted-foreground">· {applied.effective === applied.count ? t("suggestions.appliedQuiet") : t("suggestions.appliedEffective", { count: applied.effective })}</span> : null}
              </Button>
              {folded ? null : groups.applied.map((row) => <Row key={row.id} row={row} project={project} actions={actions} />)}
            </section>
          ) : null}
        </>
      )}
    </div>
  );
}

/** What stands in the tab's place before the first investigation and while it is off (D-44): the owl's title over what the tab gives; `조사 중` and `조사 못 함` sit in the head, and the rows stay as they were. */
function statusLine(project: ProjectSuggestions): "suggestions.status.firstRun" | "suggestions.status.off" | null {
  switch (project.status) {
    case "first_run_pending": return "suggestions.status.firstRun";
    case "off": return "suggestions.status.off";
    case "none_today":
    case "investigating":
    case "not_investigated":
    case "idle": return null;
  }
}

/** The Hide global instruction (B5): one line with `파일 열기` while sessions are not given it, nothing while they are. */
function GlobalInstruction({ project, actions }: { project: ProjectSuggestions; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const global = project.global;
  if (!global?.unusable) return null;
  return (
    <div className="flex min-w-0 flex-wrap items-center gap-x-sm gap-y-xxs border-b border-border py-sm text-caption" data-suggestions-global={global.unusable}>
      <span className="font-medium text-foreground">{t("suggestions.global.title")}</span>
      <span className="text-warning">{t(global.unusable === "too_large" ? "suggestions.global.too_large" : "suggestions.global.unreadable")}</span>
      <OpenFile path={global.path} actions={actions} />
    </div>
  );
}

/** `파일 열기`: the Hide global instruction in the system's editor, where the operator fixes what Hide cannot (B5, B9, B10). */
function OpenFile({ path, actions }: { path: string; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  // The path is the core's machine's; a window elsewhere has no such file to open.
  if (!actions.onCoreMachine()) return null;
  return (
    <Button variant="text-link" size="inline" className="pointer-events-auto shrink-0" title={path} onClick={() => actions.openOwnedFile(path)} data-suggestion-open-file={path}>
      {t("suggestions.local.openFile")}
    </Button>
  );
}

function Group({ name, rows, project, actions, kind }: { name: string; rows: SuggestionRow[]; project: ProjectSuggestions; actions: Actions; kind: "choose" | "applying" }) {
  if (rows.length === 0) return null;
  return (
    <section className="flex min-w-0 flex-col" aria-label={name} data-suggestions-group={kind}>
      <h3 className="flex items-baseline gap-xs pt-md pb-xs text-caption font-medium text-muted-foreground">
        {name}
        <span className="text-subtle-foreground">{rows.length}</span>
      </h3>
      {rows.map((row) => <Row key={row.id} row={row} project={project} actions={actions} />)}
    </section>
  );
}

/** How a suggestion's mark (D-37) reads in the status marks' one language: a new one is to read, mine is the operator's turn, one an agent works on is in progress. */
const SUGGESTION_MARK: Record<NonNullable<SuggestionMark>, RowMark> = { new: "unread", my_turn: "turn", working: "going" };

/** A row's mark (D-37), drawn by `StatusMark` as every list's is (operator decision 2026-12-02); an empty slot keeps the titles in line. */
export function SuggestionMarkIcon({ mark }: { mark: SuggestionMark }) {
  const { t } = useInterfaceTranslation();
  const label = mark === "new" ? t("suggestions.mark.new") : mark === "my_turn" ? t("suggestions.mark.myTurn") : mark === "working" ? t("suggestions.mark.working") : undefined;
  return <StatusMark mark={mark ? SUGGESTION_MARK[mark] : null} label={label} className="mt-xxs" data-suggestion-mark={mark ?? undefined} />;
}

/**
 * The suggestion that waits (operator decision 2026-12-29): what keeps going
 * wrong and in how many conversations, why, what is better once it is fixed,
 * and the one press; the conversations and the exact words unfold in place.
 * Once pressed, the same card says how the fix stands and what is left.
 */
function Card({ row, project, actions }: { row: SuggestionRow; project: ProjectSuggestions; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const open = useUiStore((state) => state.openSuggestion === row.id);
  const self = useRef<HTMLElement>(null);
  const offer = offered(row);
  const branch = row.attempt?.phase === "ready" ? row.attempt.branch ?? null : null;
  const ready = branch !== null && !row.attempt?.failure;
  const working = row.state === "hide_ai_working";
  const title = suggestionProblem(t, row);
  const better = row.plan?.title ?? (row.local || row.memory ? null : row.fix ?? (row.outcome === "issue" ? t("suggestions.issueFix") : null));
  const sessions = new Set(row.evidence.flatMap((evidence) => (evidence.kind === "session" && evidence.session_id ? [`${evidence.agent}:${evidence.session_id}`] : []))).size;
  useEffect(() => {
    if (open) self.current?.scrollIntoView({ block: "nearest" });
  }, [open]);
  return (
    <article ref={self} aria-label={title} className="flex min-w-0 flex-col gap-md py-lg" data-suggestion={row.id} data-suggestion-card="true" data-suggestion-state={row.state} data-suggestion-source={row.source} data-suggestion-open={open ? "true" : undefined}>
      <header className="flex min-w-0 flex-col gap-xxs">
        <div className="flex min-w-0 items-start gap-xs">
          {offer ? null : <SuggestionMarkIcon mark={suggestionMark(row.state)} />}
          <h3 className="min-w-0 flex-1 break-keep text-title font-semibold text-foreground" title={title}>{title}</h3>
          {row.auto ? <Badge data-suggestion-auto="true">{t("suggestions.auto")}</Badge> : null}
        </div>
        <span className="flex min-w-0 flex-wrap items-baseline gap-x-xs text-caption text-muted-foreground">
          {row.source === "memory" ? <span className="font-mono text-subtle-foreground" data-suggestion-memory={row.id}>{row.id}</span> : null}
          {sessions > 0 ? <span data-suggestion-seen={sessions}>{t("suggestions.seen", { count: sessions })}</span> : null}
          {sessions > 0 || row.source === "memory" ? <span aria-hidden="true">·</span> : null}
          <Button variant="text-link" size="inline" aria-expanded={open} onClick={() => useUiStore.getState().showHideAiTab("suggestions", open ? null : row.id)} data-suggestion-toggle={row.id}>
            {t(open ? "suggestions.fold" : sessions > 0 ? "suggestions.seeSessions" : "suggestions.unfold")}
          </Button>
          {branch ? <AgentLink pane={row.attempt?.agent_pane ?? null} actions={actions} /> : null}
        </span>
      </header>
      {ready ? <span className="flex items-center gap-xs text-body text-success" data-suggestion-ready="true"><CheckIcon aria-hidden="true" className="size-(--size-icon-sm)" />{t("suggestions.readyLine")}</span> : null}
      <Lines row={row} open={open} project={project} actions={actions} card />
      {!offer && row.group !== "applied" ? <AgentAsk pane={row.attempt?.agent_pane ?? null} actions={actions} /> : null}
      {(offer && row.cause) || better ? (
        <dl className={cn("grid min-w-0 grid-cols-[auto_minmax(0,1fr)] gap-x-md gap-y-sm text-body", working && "opacity-(--opacity-dimmed)")}>
          {offer && row.cause ? (
            <>
              <dt className="text-muted-foreground">{t("suggestions.why")}</dt>
              <dd className="break-keep text-subtle-foreground" data-suggestion-cause="true">{row.cause}</dd>
            </>
          ) : null}
          {better ? (
            <>
              <dt className="text-muted-foreground">{t("suggestions.better")}</dt>
              <dd className="break-keep text-foreground" data-suggestion-better="true">{better}</dd>
            </>
          ) : null}
        </dl>
      ) : null}
      {offer && (row.local || row.memory || (open && row.plan)) ? <Fix row={row} open={open} /> : null}
      {branch && !open ? <BranchSummary branch={branch} /> : null}
      {open ? <Detail row={row} project={project} actions={actions} card /> : null}
      {open && branch ? <BranchFiles row={row} branch={branch} project={project} actions={actions} /> : null}
      <Buttons row={row} project={project} actions={actions} card />
      {offer && applyOffer(row) === "pr" ? <p className="break-keep text-caption text-muted-foreground" data-suggestion-hint="fix">{t("suggestions.fixHint")}</p> : null}
      {ready ? <p className="break-keep text-caption text-muted-foreground" data-suggestion-hint="ready">{t("suggestions.readyHint")}</p> : null}
    </article>
  );
}

/** What a card's branch changed, by file, until the diffs unfold in its place. */
function BranchSummary({ branch }: { branch: SuggestionBranch }) {
  const { t } = useInterfaceTranslation();
  return (
    <div className="flex min-w-0 flex-col gap-xs rounded-md bg-secondary px-sm py-xs text-caption" data-suggestion-branch={branch.name}>
      <span className="flex min-w-0 items-center gap-sm text-muted-foreground">
        <span className="min-w-0 truncate" title={branch.name}>{t("suggestions.branch.files", { count: branch.files_total })}</span>
        <Sizes added={branch.added} removed={branch.removed} />
      </span>
      {branch.files.slice(0, 3).map((file) => (
        <span key={file.path} className="flex min-w-0 items-center gap-sm" data-suggestion-branch-name={file.path}>
          <span className="min-w-0 flex-1 truncate font-mono text-foreground" title={file.path}>{file.path}</span>
          {file.binary ? <span className="shrink-0 text-muted-foreground">{t("suggestions.card.binary")}</span> : <Sizes added={file.added} removed={file.removed} />}
        </span>
      ))}
    </div>
  );
}

function Sizes({ added, removed }: { added: number; removed: number }) {
  return (
    <span className="flex shrink-0 items-center gap-xs font-mono">
      <span className="text-pr-mergeable">+{added}</span>
      <span className="text-pr-failed">−{removed}</span>
    </span>
  );
}

function Row({ row, project, actions }: { row: SuggestionRow; project: ProjectSuggestions; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const open = useUiStore((state) => state.openSuggestion === row.id);
  const self = useRef<HTMLDivElement>(null);
  const title = suggestionTitle(t, row);
  const mark = suggestionMark(row.state);
  const working = row.state === "hide_ai_working";
  useEffect(() => {
    if (open) self.current?.scrollIntoView({ block: "nearest" });
  }, [open]);
  const toggle = () => useUiStore.getState().showHideAiTab("suggestions", open ? null : row.id);
  return (
    <div ref={self} className={cn("relative min-w-0 border-b border-border", open && "bg-card")} data-suggestion={row.id} data-suggestion-state={row.state} data-suggestion-source={row.source} data-suggestion-open={open ? "true" : undefined}>
      <RowOverlayButton aria-label={t(open ? "suggestions.closeRow" : "suggestions.openRow", { row: title })} aria-expanded={open} onClick={toggle} data-suggestion-toggle={row.id} />
      <div className="pointer-events-none relative grid min-w-0 grid-cols-[auto_1fr] gap-x-sm gap-y-xs px-xs py-sm">
        <SuggestionMarkIcon mark={mark} />
        <div className={cn("flex min-w-0 items-start gap-xs", working && "opacity-(--opacity-dimmed)")}>
          {row.source === "memory" ? <span className="mt-xxs shrink-0 font-mono text-caption text-subtle-foreground" data-suggestion-memory={row.id}>{row.id}</span> : null}
          <span className={cn("min-w-0 flex-1 break-keep text-body", row.group === "applied" ? "text-subtle-foreground" : "text-foreground", !open && "line-clamp-2")} title={title}>{title}</span>
          {row.auto ? <span className="mt-xxs shrink-0 rounded-sm bg-secondary px-xs text-micro font-medium text-subtle-foreground" data-suggestion-auto="true">{t("suggestions.auto")}</span> : null}
        </div>
        <Lines row={row} open={open} project={project} actions={actions} />
        {!offered(row) && row.group !== "applied" ? <AgentAsk pane={row.attempt?.agent_pane ?? null} actions={actions} /> : null}
        <Fix row={row} open={open} />
        {open ? <Detail row={row} project={project} actions={actions} /> : null}
        {open && row.attempt?.phase === "ready" && row.attempt.branch ? <BranchFiles row={row} branch={row.attempt.branch} project={project} actions={actions} /> : null}
        <Buttons row={row} project={project} actions={actions} />
      </div>
    </div>
  );
}

/**
 * The row's second line: 놓친 것 for a suggestion not pressed yet (with
 * `문서로는 안 됐어요` when it came back after a merge, `넘어갔지만 다시
 * 생겼어요` after a skip), the attempt once pressed, with a refusal's reason
 * above a ready branch's line and `에이전트 ↗` once, the watch once merged.
 */
function Lines({ row, open, project, actions, card = false }: { row: SuggestionRow; open: boolean; project: ProjectSuggestions; actions: Actions; card?: boolean }) {
  const { t } = useInterfaceTranslation();
  const working = row.state === "hide_ai_working";
  const attempt = attemptLine(t, row);
  const local = localLine(t, row, project.global?.unusable ?? null);
  // A card is titled by the problem and gives the cause a place of its own.
  const reason = card ? null : suggestionReason(t, row);
  return (
    <div className={cn("col-start-2 flex min-w-0 flex-col gap-xxs text-caption empty:hidden", working && "opacity-(--opacity-dimmed)")}>
      {reason ? <span className={cn("min-w-0 break-words text-muted-foreground", !open && "line-clamp-2")} data-suggestion-reason="true">{reason}</span> : null}
      {local ? (
        <span className="flex min-w-0 flex-wrap items-center gap-x-sm" data-suggestion-local={row.local?.failure ?? (row.local?.recurred ? "recurred" : row.local?.present ? "present" : "held")}>
          <span className={cn("min-w-0 break-words", local.tone === "warning" ? "text-warning" : local.tone === "success" ? "text-success" : "text-muted-foreground")}>{local.text}</span>
          {local.openFile && project.global ? <OpenFile path={project.global.path} actions={actions} /> : null}
        </span>
      ) : null}
      {row.escalated ? (
        <span className="flex min-w-0 items-center gap-xs" data-suggestion-escalated={row.escalated.level}>
          <span className="shrink-0 text-warning">{t("suggestions.escalated")}</span>
          {row.escalated.previous_pr_url ? <PrLink project={project} actions={actions} url={row.escalated.previous_pr_url} reference={row.escalated.previous_pr_reference ?? null} label={row.escalated.previous_pr_reference ? t("suggestions.previousPr", { pull: pullName({ number: row.escalated.previous_pr_reference.number, reference: row.escalated.previous_pr_reference }) }) : row.escalated.previous_pr_url} /> : null}
        </span>
      ) : null}
      {row.returned_after_skip ? <span className="text-warning" data-suggestion-returned="true">{t("suggestions.returnedAfterSkip")}</span> : null}
      {!card && offered(row) && row.cause && (open || !row.plan) ? (
        <span className={cn("min-w-0 text-muted-foreground", !open && "truncate")} title={row.cause} data-suggestion-cause="true">
          <span className="font-medium text-subtle-foreground">{t("suggestions.cause")}</span> · {row.cause}
        </span>
      ) : null}
      {offered(row) && row.hold === "auto_pr_unreviewed" ? <span className="text-muted-foreground" data-suggestion-hold="auto_pr_unreviewed">{t("suggestions.waitsForAutoPr")}</span> : null}
      {!offered(row) && attempt && !(attempt.branch && attempt.branch.again === null) ? (
        <span className="flex min-w-0 items-center gap-sm" data-suggestion-attempt={row.attempt?.phase} data-suggestion-failure={row.attempt?.failure ?? undefined}>
          {row.attempt?.phase === "pr_open" && row.attempt.url ? (
            <PrLink project={project} actions={actions} url={row.attempt.url} reference={row.attempt.reference ?? null} label={attempt.text} className="min-w-0 truncate text-warning hover:text-warning" />
          ) : (
            <span className={cn("min-w-0 truncate", attempt.tone === "warning" ? "text-warning" : attempt.tone === "destructive" ? "text-destructive" : "text-muted-foreground")} title={attempt.text}>{attempt.text}</span>
          )}
          {row.attempt && (row.attempt.phase === "starting" || row.attempt.phase === "working" || row.attempt.phase === "merging" || row.attempt.phase === "syncing") ? <Elapsed since={row.attempt.started_at_unix_ms} className="shrink-0 text-muted-foreground" /> : null}
          {row.attempt?.url && row.attempt.phase !== "pr_open" && attemptLinkLabel(row.attempt, row.outcome, t) ? <PrLink project={project} actions={actions} url={row.attempt.url} reference={row.attempt.reference ?? null} label={attemptLinkLabel(row.attempt, row.outcome, t)!} /> : null}
          {/* A ready branch's line below names the agent once. */}
          {row.attempt?.phase === "ready" && row.attempt.branch ? null : <AgentLink pane={row.attempt?.agent_pane ?? null} actions={actions} />}
        </span>
      ) : null}
      {attempt?.files ? (
        <span className={cn("min-w-0 break-words font-mono text-muted-foreground", !open && "truncate")} title={attempt.files.join("\n")} data-suggestion-unsaved={attempt.files.length}>{attempt.files.join(", ")}</span>
      ) : null}
      {row.attempt?.phase === "ready" && !row.attempt.failure && row.attempt.branch?.moved_to ? (
        <span className="min-w-0 break-words text-muted-foreground" data-suggestion-moved-to={row.attempt.branch.moved_to}>{t("suggestions.branch.movedTo", { branch: row.attempt.branch.moved_to })}</span>
      ) : null}
      {row.attempt?.phase === "ready" && row.attempt.branch && !card ? <BranchLine row={row} branch={row.attempt.branch} project={project} actions={actions} /> : null}
      {row.attempt?.phase === "failed" && row.cause && !attempt?.worded ? (
        <span className={cn("min-w-0 break-words text-muted-foreground", !open && "truncate")} title={row.cause} data-suggestion-failure-detail="true">{row.cause}</span>
      ) : null}
      {row.group === "applied" && row.state === "watching" && row.watch ? (
        <span className="text-muted-foreground" data-suggestion-watch={`${row.watch.sessions_seen}/${row.watch.sessions_needed}`}>{t("suggestions.watching", { seen: row.watch.sessions_seen, needed: row.watch.sessions_needed })}</span>
      ) : null}
      {row.group === "applied" && row.state === "effective" ? <span className="text-success" data-suggestion-effective="true">{t("suggestions.effective")}</span> : null}
    </div>
  );
}

/** A pull request or issue the row names: a pull request, which its host's unit named, opens in the PR panel; an issue in the browser. */
function PrLink({ project, actions, url, reference, label, className }: { project: ProjectSuggestions; actions: Actions; url: string; reference: ChangeRequestRef | null; label: string; className?: string }) {
  return (
    <Button variant="text-link" size="inline" className={cn("pointer-events-auto shrink-0", className)} title={label} onClick={() => (reference ? actions.openSessionPullRequest({ workspace_id: project.workspace_id, number: reference.number, url, reference }) : actions.openLink(url, false))} data-suggestion-link={url}>
      {label}
    </Button>
  );
}

/** The applying agent's row in the agent lists, by its pane, while it lives; Hide AI's agents are in no list the operator works from, so every pane is searched. */
function useAttemptAgent(pane: string | null): AgentRow | null {
  return useShellStore((state) => (pane ? allAgents(state.agents, state.rest?.status?.remote).find((agent) => agent.pane_id === pane) ?? null : null));
}

/** `에이전트 ↗` while the applying agent lives: it opens that agent's pane. */
function AgentLink({ pane, actions }: { pane: string | null; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const agent = useAttemptAgent(pane);
  if (!agent) return null;
  return (
    <Button variant="text" size="inline" className="pointer-events-auto ml-auto shrink-0" aria-label={t("suggestions.openAgent")} onClick={() => actions.openAgent(agent.pane_id)} data-suggestion-agent={agent.pane_id}>
      {t("suggestions.agent")}
    </Button>
  );
}

/**
 * The applying agent's question (`에이전트가 물어요`), in the words the
 * agent lists give it, with the way to its session, where it is answered;
 * nothing while the agent asks nothing.
 */
function AgentAsk({ pane, actions }: { pane: string | null; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const agent = useAttemptAgent(pane);
  if (!agent?.state.asking) return null;
  const line = sidebarLine(agent);
  const parts = line ? lineParts(t, agent, line) : null;
  const question = [parts?.lead, parts?.text].filter(Boolean).join(" · ");
  return (
    <div className="pointer-events-auto col-start-2 flex min-w-0 flex-col gap-xxs rounded-xs bg-secondary px-sm py-xs text-caption" data-suggestion-asking={agent.pane_id}>
      <span className="font-medium text-warning">{t("suggestions.asking")}</span>
      {question ? <span className="min-w-0 break-words text-foreground">{question}</span> : null}
      <Button variant="secondary" className="self-start" size="sm" onClick={() => actions.openAgent(agent.pane_id)} data-suggestion-answer={agent.pane_id}>{t("suggestions.answerInSession")}</Button>
    </div>
  );
}

/** The one file a branch changed, whose diff opens straight away; none for more. */
function onlyFile(branch: SuggestionBranch): string | null {
  return branch.files_total === 1 && branch.files.length === 1 ? branch.files[0]!.path : null;
}

/**
 * A ready branch's line (PRD hide-ai-branch-first-apply B3, B4): `바뀐 것
 * 보기`, the branch, its file count and +/−. The press opens the branch's
 * card as a card tab on a desk, or its one file's diff straight away; the checkout
 * in front stays where it is.
 */
function BranchLine({ row, branch, project, actions }: { row: SuggestionRow; branch: SuggestionBranch; project: ProjectSuggestions; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  return (
    <span className="flex min-w-0 items-center gap-sm" data-suggestion-branch={branch.name}>
      <Button variant="text-link" size="inline" className="pointer-events-auto shrink-0 text-warning hover:text-warning" onClick={() => actions.openBranchCard(project.workspace_id, row.id, onlyFile(branch))} data-suggestion-branch-view={row.id}>
        {t("suggestions.branch.view")}
      </Button>
      <span className="min-w-0 truncate font-mono text-subtle-foreground" title={branch.name}>{branch.name}</span>
      <span className="shrink-0 text-muted-foreground">{t("suggestions.branch.files", { count: branch.files_total })}</span>
      <span className="shrink-0 font-mono text-pr-mergeable">+{branch.added}</span>
      <span className="shrink-0 font-mono text-pr-failed">−{branch.removed}</span>
      <AgentLink pane={row.attempt?.agent_pane ?? null} actions={actions} />
    </span>
  );
}

/**
 * 고칠 것 above a choice's buttons (D-51, B10, B14), so what a press does is
 * read before it: the core's fix, or for an issue without one why it becomes
 * an issue.
 */
function Fix({ row, open }: { row: SuggestionRow; open: boolean }) {
  const { t } = useInterfaceTranslation();
  if (!offered(row)) return null;
  if (row.local) return <LocalFix row={row} line={row.local.line} open={open} />;
  if (row.plan) return <PlanFix row={row} plan={row.plan} open={open} />;
  if (row.memory) return <MemoryFix row={row} open={open} />;
  const text = row.fix ?? (row.outcome === "issue" ? t("suggestions.issueFix") : null);
  if (!text) return null;
  return (
    <div className="col-start-2 flex min-w-0 flex-col gap-xxs" data-suggestion-fix={row.id}>
      <span className="text-micro text-muted-foreground">{t("suggestions.fix")}</span>
      <p className={cn("whitespace-pre-wrap break-keep text-caption text-foreground", !open && "line-clamp-2")}>{text}</p>
    </div>
  );
}

/** A document fix before the press: the file it changes, `새 파일` when the repository has none yet, and the words it writes. */
function PlanFix({ row, plan, open }: { row: SuggestionRow; plan: SuggestionPlan; open: boolean }) {
  const { t } = useInterfaceTranslation();
  return (
    <div className="col-start-2 flex min-w-0 flex-col gap-xxs" data-suggestion-fix={row.id} data-suggestion-plan={plan.path}>
      <span className="flex min-w-0 items-center gap-xs text-caption">
        <FileTextIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-muted-foreground" />
        <span className="min-w-0 truncate font-mono text-foreground" title={plan.path}>{plan.path}</span>
        {plan.new_file ? <Badge data-suggestion-plan-new="true">{t("suggestions.plan.newFile")}</Badge> : null}
      </span>
      <p className={cn("whitespace-pre-wrap break-words rounded-xs bg-secondary px-xs py-xxs font-mono text-caption text-foreground", !open && "line-clamp-3")} data-suggestion-draft="true">{plan.draft}</p>
    </div>
  );
}

/**
 * A Memory card offered for the documents: how often the operator said it
 * and agents read it, and, opened, the card itself and that the agent picks
 * the document and shows the branch before it merges.
 */
function MemoryFix({ row, open }: { row: SuggestionRow; open: boolean }) {
  const { t } = useInterfaceTranslation();
  const memory = row.memory!;
  const counts = [
    memory.human_sessions > 0 ? t("suggestions.memory.said", { count: memory.human_sessions }) : null,
    memory.pulled_sessions > 0 ? t("suggestions.memory.pulled", { count: memory.pulled_sessions }) : null,
  ].filter(Boolean).join(" · ");
  return (
    <div className="col-start-2 flex min-w-0 flex-col gap-xxs text-caption" data-suggestion-fix={row.id} data-suggestion-memory-card={row.id}>
      {counts ? <span className="text-muted-foreground">{counts}</span> : null}
      {open && memory.body ? (
        <>
          <span className="text-micro text-muted-foreground">{t("suggestions.memory.body")}</span>
          <p className="whitespace-pre-wrap break-keep rounded-xs bg-secondary px-xs py-xxs text-foreground" data-suggestion-memory-body="true">{memory.body}</p>
        </>
      ) : null}
      {open ? <span className="text-muted-foreground" data-suggestion-memory-where="true">{t("suggestions.memory.where")}</span> : null}
    </div>
  );
}

/** The one line a global instruction row writes, as it will read in the file (PRD memory-self-improve B6). */
function LocalFix({ row, line, open }: { row: SuggestionRow; line: string; open: boolean }) {
  const { t } = useInterfaceTranslation();
  return (
    <div className="col-start-2 flex min-w-0 flex-col gap-xxs" data-suggestion-fix={row.id} data-suggestion-local-line="true">
      <span className="text-micro text-muted-foreground">{t("suggestions.local.target")}</span>
      <p className={cn("whitespace-pre-wrap break-words rounded-xs bg-secondary px-xs py-xxs text-caption text-foreground", !open && "line-clamp-2")}>{line}</p>
    </div>
  );
}

/** A row in full (B10): the evidence it rests on, and 고칠 것 once it was pressed; evidence that is gone stays, dimmed, and opens nothing. */
function Detail({ row, project, actions, card = false }: { row: SuggestionRow; project: ProjectSuggestions; actions: Actions; card?: boolean }) {
  const { t } = useInterfaceTranslation();
  return (
    <div className="col-start-2 flex min-w-0 flex-col gap-sm pt-xs" data-suggestion-detail={row.id}>
      {row.local && !offered(row) ? <LocalFix row={row} line={row.local.line} open /> : null}
      {/* A finished branch shows what it wrote, so the words planned before it give way. */}
      {row.plan && !offered(row) && !row.attempt?.branch ? <PlanFix row={row} plan={row.plan} open /> : null}
      {!card && row.fix && !row.local && !row.plan && !offered(row) ? (
        <div className="flex flex-col gap-xxs">
          <span className="text-micro text-muted-foreground">{t("suggestions.fix")}</span>
          <p className="whitespace-pre-wrap break-keep text-caption text-foreground">{row.fix}</p>
        </div>
      ) : null}
      {row.evidence.length > 0 ? <EvidenceList row={row} project={project} actions={actions} /> : null}
    </div>
  );
}

/**
 * The evidence a row rests on. A ready branch folds it to one line with
 * `펼치기`, so what merges stays above its buttons.
 */
function EvidenceList({ row, project, actions }: { row: SuggestionRow; project: ProjectSuggestions; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const ready = row.attempt?.phase === "ready";
  const [unfolded, setUnfolded] = useState(false);
  if (ready && !unfolded) {
    return (
      <div className="flex min-w-0 items-center gap-sm text-caption" data-suggestion-evidence-folded={row.evidence.length}>
        <span className="text-muted-foreground">{t("suggestions.evidenceFolded", { count: row.evidence.length })}</span>
        <Button variant="text-link" size="inline" className="pointer-events-auto shrink-0" onClick={() => setUnfolded(true)} data-suggestion-evidence-unfold={row.id}>{t("suggestions.unfold")}</Button>
      </div>
    );
  }
  return (
    <div className="flex flex-col gap-xxs">
      <span className="text-micro text-muted-foreground">{t("suggestions.evidence")}</span>
      {row.evidence.map((evidence, index) => <Evidence key={index} evidence={evidence} project={project} actions={actions} />)}
    </div>
  );
}

/**
 * A ready branch's changed files inside its open row, right above its
 * buttons (PRD hide-ai-branch-first-apply B4): each file with its +/−, and
 * under the open one its diff against the base, the first file to begin
 * with; pressing the open file again folds it. The diff is the one the
 * branch card reads, asked for while a file is open, and its box scrolls
 * inside a fixed height so the buttons stay in reach.
 */
function BranchFiles({ row, branch, project, actions }: { row: SuggestionRow; branch: SuggestionBranch; project: ProjectSuggestions; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  // `undefined` until a press: the first file opens; `null` once folded.
  const [chosen, setChosen] = useState<string | null | undefined>(undefined);
  const first = branch.files[0]?.path ?? null;
  const path = chosen === null ? null : chosen !== undefined && branch.files.some((file) => file.path === chosen) ? chosen : first;
  const workspace = project.workspace_id;
  useEffect(() => {
    actions.suggestionBranchFile(workspace, row.id, path);
    return () => actions.suggestionBranchFile(workspace, row.id, null);
  }, [actions, workspace, row.id, path]);
  return (
    <section className="col-start-2 flex min-w-0 flex-col gap-xxs pt-xs" aria-label={t("suggestions.card.files")} data-suggestion-branch-files={branch.files_total}>
      <div className="flex items-center gap-xs text-caption">
        <span className="font-medium text-foreground">{t("suggestions.card.files")}</span>
        <span className="text-muted-foreground">{branch.files_total}</span>
        <span className="ml-auto font-mono text-micro text-pr-mergeable">+{branch.added}</span>
        <span className="font-mono text-micro text-pr-failed">−{branch.removed}</span>
      </div>
      <ul className="flex flex-col" role="list">
        {branch.files.map((file) => (
          <li key={file.path} className="flex min-w-0 flex-col gap-xxs">
            <RowButton aria-expanded={file.path === path} onClick={() => setChosen(file.path === path ? null : file.path)} className={cn("pointer-events-auto py-xxs text-caption", file.path === path && "bg-accent")} title={file.path} data-suggestion-branch-file={file.path}>
              <ChevronRightIcon aria-hidden="true" className={cn("size-(--size-icon-sm) shrink-0 text-muted-foreground", file.path === path && "rotate-90")} />
              <span className="min-w-0 flex-1 truncate font-mono">{file.path}</span>
              {file.binary ? <span className="shrink-0 text-micro text-muted-foreground">{t("suggestions.card.binary")}</span> : (
                <>
                  <span className="shrink-0 font-mono text-micro text-pr-mergeable">+{file.added}</span>
                  <span className="shrink-0 font-mono text-micro text-pr-failed">−{file.removed}</span>
                </>
              )}
            </RowButton>
            {file.path === path ? <div className="pointer-events-auto min-w-0" data-suggestion-branch-diff={file.path}><BranchFileDiff workspaceId={workspace} rowId={row.id} path={file.path} inline /></div> : null}
          </li>
        ))}
        {branch.files_total > branch.files.length ? <li className="py-xxs text-micro text-muted-foreground">{t("suggestions.card.filesMore", { shown: branch.files.length, total: branch.files_total })}</li> : null}
      </ul>
    </section>
  );
}

function Evidence({ evidence, project, actions }: { evidence: SuggestionEvidence; project: ProjectSuggestions; actions: Actions }) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  const device = useShellStore((state) => catalogWorkspaces(state.rest).find((row) => row.id === project.workspace_id)?.device_id ?? null);
  const signal = t(`suggestions.signal.${evidence.signal}`);
  const session = evidence.kind === "session" && evidence.agent && evidence.session_id && device ? { device_id: device, agent: evidence.agent, session_id: evidence.session_id } : null;
  const pull = evidence.kind === "pr" && evidence.url && evidence.pr_number !== null ? { workspace_id: project.workspace_id, number: evidence.pr_number, url: evidence.url, reference: evidence.reference ?? null } : null;
  const openable = !evidence.gone && (session !== null || pull !== null);
  const name = evidence.kind === "pr" && evidence.pr_number !== null ? pullName({ number: evidence.pr_number, reference: evidence.reference }) : t("suggestions.evidence.session");
  const said = evidence.excerpt ? (
    <p className="min-w-0 whitespace-pre-wrap break-words border-l-2 border-border pl-sm text-caption text-muted-foreground" data-suggestion-excerpt="true">{evidence.excerpt}</p>
  ) : evidence.unreadable ? (
    <span className="text-caption text-warning" data-suggestion-excerpt-unreadable="true">{t("suggestions.evidence.unreadable")}</span>
  ) : null;
  if (evidence.thread) {
    // A Hide Bot thread's words name it by the thread chip, where a session's name their session, and a press opens the
    // thread at them (PRD bot-thread-analysis D-10, B15); a thread deleted since dims it (B17).
    const source = evidence.gone ? { ...evidence.thread, gone: true as const } : evidence.thread;
    return (
      <div className="flex min-w-0 flex-col gap-xxs">
        <div className="grid min-w-0 grid-cols-[auto_1fr_auto] items-center gap-x-sm text-caption" data-suggestion-evidence="thread" data-suggestion-evidence-gone={source.gone ? "true" : undefined}>
          <span className="pointer-events-auto flex min-w-0"><ThreadSourceChip source={source} actions={actions} /></span>
          <span className="flex min-w-0 items-center gap-xs">
            {evidence.improvement ? <Badge data-suggestion-evidence-improvement={evidence.improvement}>{t(`suggestions.improvement.${evidence.improvement}`)}</Badge> : null}
            <span className="min-w-0 truncate text-subtle-foreground">{[evidence.improvement ? null : signal, source.gone ? t("suggestions.evidence.gone") : null].filter(Boolean).join(" · ")}</span>
          </span>
          <span className="shrink-0 font-mono text-muted-foreground">{sourceTime(evidence.at_unix_ms, language)}</span>
        </div>
        {said ? <div className="ml-sm">{said}</div> : null}
      </div>
    );
  }
  return (
    <div className="flex min-w-0 flex-col gap-xxs">
      <button
        type="button"
        disabled={!openable}
        className={cn("pointer-events-auto grid min-w-0 grid-cols-[auto_1fr_auto] items-center gap-x-sm rounded-xs text-left text-caption outline-none enabled:hover:bg-accent focus-visible:ring-1 focus-visible:ring-ring", evidence.gone && "opacity-(--opacity-dimmed)")}
        onClick={() => (session ? actions.openSessionRecord(session) : pull ? actions.openSessionPullRequest(pull) : undefined)}
        data-suggestion-evidence={evidence.kind}
        data-suggestion-evidence-gone={evidence.gone ? "true" : undefined}
      >
        {evidence.agent ? <AgentLogo agent={evidence.agent} /> : <span aria-hidden="true" className="size-(--size-icon-lg)" />}
        {evidence.given ? (
        <span className="flex min-w-0 items-center gap-xs">
          <Badge data-suggestion-evidence-given={evidence.given}>{t(evidence.given === "index" ? "suggestions.evidence.givenIndex" : "suggestions.evidence.givenBody")}</Badge>
          <span className="min-w-0 truncate text-subtle-foreground">{name} · {signal}{evidence.gone ? ` · ${t("suggestions.evidence.gone")}` : ""}</span>
        </span>
      ) : evidence.improvement ? (
          <span className="flex min-w-0 items-center gap-xs">
            <Badge data-suggestion-evidence-improvement={evidence.improvement}>{t(`suggestions.improvement.${evidence.improvement}`)}</Badge>
            <span className="min-w-0 truncate text-subtle-foreground">{name}{evidence.gone ? ` · ${t("suggestions.evidence.gone")}` : ""}</span>
          </span>
        ) : (
          <span className="min-w-0 truncate text-subtle-foreground">{name} · {signal}{evidence.gone ? ` · ${t("suggestions.evidence.gone")}` : ""}</span>
        )}
        <span className="shrink-0 font-mono text-muted-foreground">{sourceTime(evidence.at_unix_ms, language)}</span>
      </button>
      {said ? <div className="ml-sm pl-(--size-icon-lg)">{said}</div> : null}
    </div>
  );
}

/**
 * A choice's `문서 고치기` or `이슈로 남기기` (B10, B14), `GitHub 연결 필요`
 * in its place (B18) unless the project's host files no issues, a ready branch's choices, and a failed
 * attempt's `다시 시도` (B12), each
 * with a quiet `넘어가기` beside it (D-51, B16). A global instruction row
 * offers `Hide 전역 지시에 넣기` with the preview it was shown, held while it
 * cannot be written, and `되돌리기` once it went in (PRD memory-self-improve
 * B8, B9).
 */
function Buttons({ row, project, actions, card = false }: { row: SuggestionRow; project: ProjectSuggestions; actions: Actions; card?: boolean }) {
  const { t } = useInterfaceTranslation();
  const id = project.workspace_id;
  // A host that files no issues, such as gitlab.com for now, holds an issue row for good: nothing to connect, so no hold is drawn.
  const host = useProjectHost(id);
  const offer = applyOffer(row);
  const line = !offered(row) && row.group !== "applied" ? attemptLine(t, row) : null;
  const retry = line?.retry === true;
  if (line?.branch) return <BranchButtons row={row} project={project} actions={actions} again={line.branch.again} card={card} />;
  const revert = row.group === "applied" && row.local !== null && row.local !== undefined && row.local.failure !== "edited";
  if (revert) {
    return (
      <div className="col-start-2 flex flex-wrap items-center gap-xs pt-xxs">
        <Button className="pointer-events-auto" size="sm" variant="outline" onClick={() => actions.suggestionAction(id, row.id, "revert")} data-suggestion-revert={row.id}>{t("suggestions.local.revert")}</Button>
      </div>
    );
  }
  if (offer === null && !retry) return null;
  return (
    <div className="col-start-2 flex flex-wrap items-center gap-xs pt-xxs">
      {offer === "local" || offer === "local_held" ? (
        <Button variant={card ? "default" : "secondary"} className="pointer-events-auto" size="sm" disabled={offer === "local_held"} onClick={() => row.local?.preview != null && actions.suggestionAction(id, row.id, "apply", row.local.preview)} data-suggestion-apply={offer}>
          {t(row.local?.failure === "write_failed" ? "suggestions.retry" : "suggestions.makeLocal")}
        </Button>
      ) : offer === "github_needed" ? (
        servesSuggestions(host) ? <span className="text-caption text-muted-foreground" data-suggestion-github-needed="true">{t("suggestions.githubNeeded")}</span> : null
      ) : offer ? (
        <Button className="pointer-events-auto" size="sm" variant={card ? "default" : "secondary"} onClick={() => actions.suggestionAction(id, row.id, "apply")} data-suggestion-apply={offer}>
          {card && offer === "pr" ? t("suggestions.fixIt") : offer === "issue" ? t("suggestions.makeIssue") : row.plan ? t("suggestions.makePrFile", { file: fileName(row.plan.path) }) : t("suggestions.makePr")}
        </Button>
      ) : null}
      {retry ? <Button className="pointer-events-auto" size="sm" variant="outline" onClick={() => actions.suggestionAction(id, row.id, "retry")} data-suggestion-retry={row.id}>{t("suggestions.retry")}</Button> : null}
      <Button className="pointer-events-auto text-muted-foreground" size="sm" variant="ghost" onClick={() => actions.suggestionAction(id, row.id, "dismiss")} data-suggestion-dismiss={row.id}>{t("suggestions.dismiss")}</Button>
    </div>
  );
}

/**
 * A ready branch's choices (PRD hide-ai-branch-first-apply D-03, B6-B10, as
 * changed for GitHub Projects). Without GitHub the local main is the real one:
 * `main에 합치기`. Where GitHub is connected main moves on GitHub, never by a
 * local merge alone: `PR 올리기` first, and `{base}에 바로 올리기`, which
 * merges and pushes, only while the core read that GitHub's base takes a
 * direct push; a base that takes pull requests only says so in its place, and
 * an unread one shows nothing. A quiet `버리기` either way. A refused merge
 * puts its answer first: `다시 시도` merges again (where the base conflicts,
 * Hide remakes the branch on it and merges once that is ready), and a push
 * GitHub did not take leaves `PR 올리기`.
 * A push that found the local base apart from GitHub's offers `PR 올리기`
 * first, since the pull request goes up from the branch whatever main holds,
 * and `내 커밋을 브랜치로 옮기고 main 맞추기`, which keeps main's own commits
 * on a new branch and puts main on GitHub's.
 */
export function BranchButtons({ row, project, actions, again, className, card = false }: { row: SuggestionRow; project: ProjectSuggestions; actions: Actions; again: BranchChoice["again"]; className?: string; card?: boolean }) {
  const { t } = useInterfaceTranslation();
  const id = project.workspace_id;
  const branch = row.attempt?.branch;
  const base = branch?.base ?? "main";
  const github = project.github === "connected";
  const pr = github && row.outcome === "pr";
  const push = pr && again !== "pr" && again !== "sync" ? branch?.push ?? "unknown" : "unknown";
  return (
    <div className={cn("col-start-2 flex flex-wrap items-center gap-xs pt-xxs", className)} data-suggestion-branch-buttons={row.id}>
      {github ? null : (
        <Button variant={card ? "default" : "secondary"} className="pointer-events-auto" size="sm" onClick={() => actions.suggestionAction(id, row.id, "merge")} data-suggestion-merge={row.id}>{t(again === "merge" ? "suggestions.retry" : "suggestions.branch.merge", { base })}</Button>
      )}
      {pr ? <Button variant={card ? "default" : "secondary"} className="pointer-events-auto" size="sm" onClick={() => actions.suggestionAction(id, row.id, "open_pr")} data-suggestion-open-pr={row.id}>{t("suggestions.branch.openPr")}</Button> : null}
      {again === "sync" ? <Button className="pointer-events-auto" size="sm" variant="outline" onClick={() => actions.suggestionAction(id, row.id, "sync_base")} data-suggestion-sync-base={row.id}>{t("suggestions.branch.sync", { base })}</Button> : null}
      {push === "allowed" ? (
        <Button className="pointer-events-auto" size="sm" variant="outline" onClick={() => actions.suggestionAction(id, row.id, "merge_push")} data-suggestion-merge-push={row.id}>{t(again === "merge" ? "suggestions.retry" : "suggestions.branch.mergePush", { base })}</Button>
      ) : push === "pr_only" ? (
        <span className="text-caption text-muted-foreground" data-suggestion-pr-only={row.id}>{t("suggestions.branch.prOnly")}</span>
      ) : null}
      {card && branch ? (
        <Button className="pointer-events-auto" size="sm" variant="secondary" title={branch.name} onClick={() => actions.openBranchCard(id, row.id, onlyFile(branch))} data-suggestion-branch-view={row.id}>{t("suggestions.branch.view")}</Button>
      ) : null}
      <Button className="pointer-events-auto text-muted-foreground" size="sm" variant="ghost" onClick={() => actions.suggestionAction(id, row.id, "discard")} data-suggestion-discard={row.id}>{t("suggestions.branch.discard")}</Button>
    </div>
  );
}

/**
 * The words of an attempt's link: the issue it opened, or its pull request as its host names it; null when the
 * attempt carries neither a number nor a reference, so no link is drawn rather than a made-up number.
 */
function attemptLinkLabel(attempt: NonNullable<SuggestionRow["attempt"]>, outcome: SuggestionRow["outcome"], t: ReturnType<typeof useInterfaceTranslation>["t"]): string | null {
  if (outcome === "issue" && attempt.pr_number === null) return t("suggestions.openIssue");
  const number = attempt.pr_number ?? attempt.reference?.number ?? null;
  return number === null ? null : pullName({ number, reference: attempt.reference });
}
