import { ArchiveRestoreIcon, ChevronDownIcon, ChevronRightIcon, FileIcon, LoaderCircleIcon, MoreHorizontalIcon, RefreshCwIcon, SearchIcon, SettingsIcon, SparklesIcon, Trash2Icon, Undo2Icon, UserIcon } from "lucide-react";
import { namedHost, pullHost, pullLabel, useProjectHost } from "./codeHost";
import { useUiStore } from "./ui";
import { useEffect, useRef, useState, type ReactNode } from "react";
import type { Actions } from "./actions";
import { AgentLogo } from "./components/agent-logo";
import { HideAiExplainer } from "./components/hide-ai-explainer";
import { memorySteps } from "./hideAiSteps";
import { PrMark } from "./components/pr-mark";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "./components/ui/alert-dialog";
import { Button } from "./components/ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "./components/ui/dropdown-menu";
import { Checkbox } from "./components/ui/checkbox";
import { RowOverlayButton } from "./components/ui/row-button";
import { Input } from "./components/ui/input";
import { Switch } from "./components/ui/switch";
import { useInterfaceTranslation } from "./i18n/client";
import { formatDateTime } from "./i18n/format";
import type { MessageKey } from "./i18n/catalogs";
import { requireInterfaceLanguage } from "./i18n/locale";
import { cn } from "./lib/utils";
import { MEMORY_BATCH_LIMIT, cardName, checkedCorrections, confirmedCorrections, memoryCards, memoryGroups, memoryTabQuestions, memoryTime, sourceTime, visibleCards, type DocumentQuestion, type MemoryGroup } from "./memoryList";
import { catalogWorkspaces, frontCheckout, type MemoryCard, type MemoryCardKind, type MemoryChange, type MemoryRow, type ProjectMemory } from "./snapshot";
import { useShellStore } from "./store";

const KIND: Record<MemoryCardKind, MessageKey> = { rule: "memory.kind.rule", decision: "memory.kind.decision", lesson: "memory.kind.lesson", fact: "memory.kind.fact", preference: "memory.kind.preference", habit: "memory.kind.habit" };

/**
 * The lane's Memory tool (PRD project-memory-v2 D-17, B19-B32; PRD
 * right-lane D-01): the front checkout's Project, which the tool rail opens
 * (`useMemoryProject`); until the core answers for that Project, the tool reads.
 */
export function MemoryTab({ actions }: { actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const projectId = useShellStore((state) => frontCheckout(state.rest)?.workspace_id ?? null);
  const memory = useShellStore((state) => state.memory?.project ?? null);
  const opened = memory && memory.workspace_id === projectId ? memory : null;
  if (!projectId) return <p className="p-lg text-caption text-muted-foreground">{t("history.openWorkspace")}</p>;
  if (!opened || (opened.loading && opened.rows.length === 0 && !opened.unavailable)) {
    return (
      <p role="status" className="p-lg text-caption text-muted-foreground">
        {t("memory.reading")}
      </p>
    );
  }
  return <MemoryBody project={opened} actions={actions} />;
}

/**
 * Opens the front checkout's Project's Memory while the tool rail shows,
 * whatever the lane holds, so the Memory icon's dot says when the Project has
 * something to ask (B28). The core keeps one opened Project per daemon: the
 * rail names its Project when it shows, when the front Project changes, and
 * when its window comes forward after another window named another one, so
 * two windows never take it from each other in a loop.
 */
export function useMemoryProject(actions: Actions, requested?: string | null) {
  const settingsOpen = useUiStore((state) => state.overlay === "project_settings");
  const frontId = useShellStore((state) => frontCheckout(state.rest)?.workspace_id ?? null);
  const projectId = requested !== undefined ? requested : settingsOpen ? null : frontId;
  const live = useShellStore((state) => state.connection === "live");
  const opened = useShellStore((state) => projectId !== null && state.memory?.project?.workspace_id === projectId);
  const openedRef = useRef(opened);
  openedRef.current = opened;
  useEffect(() => {
    if (!live || !projectId) return;
    actions.memoryOpen(projectId);
    const reclaim = () => {
      if (!openedRef.current) actions.memoryOpen(projectId);
    };
    window.addEventListener("focus", reclaim);
    return () => window.removeEventListener("focus", reclaim);
  }, [actions, live, projectId]);
}

/**
 * How many older cards the line says were cleared to make room, with the
 * ref its line takes. The line is said once: when it is in view on a
 * visible page the tab tells the core the cards are seen, and once the core
 * counts none, the open tab keeps saying it, so it is gone only the next
 * time the tab opens unless more are cleared. A mark that was not sent is
 * sent again when the line is next in view.
 */
function useEvictedCards(project: ProjectMemory, actions: Actions): { count: number; lineRef: (line: HTMLElement | null) => void } {
  const id = project.workspace_id;
  const shown = project.enabled && !project.capacity_reached && project.evicted_cards > 0;
  const through = project.evicted_through_unix_ms;
  const [line, lineRef] = useState<HTMLElement | null>(null);
  const visible = useLineVisible(line);
  const [said, setSaid] = useState<{ id: string; count: number } | null>(null);
  const pending = useRef<{ id: string; through: number; count: number } | null>(null);
  useEffect(() => {
    if (shown) {
      if (!visible || through === null) return;
      if (pending.current?.id === id && pending.current.through >= through) return;
      if (actions.memoryEvictionsSeen(id, through)) pending.current = { id, through, count: project.evicted_cards };
      return;
    }
    if (pending.current?.id !== id) return;
    // The core counts none now: it took the mark this tab sent. A line gone
    // while cards are still counted (the Memory filled, or was turned off)
    // says nothing of the mark, so it is sent again when the line returns.
    if (project.evicted_cards === 0) setSaid({ id, count: pending.current.count });
    pending.current = null;
  }, [actions, id, shown, visible, through, project.evicted_cards]);
  const count = shown ? project.evicted_cards : said?.id === id ? said.count : 0;
  return { count, lineRef };
}

/** Whether `line` is in view on a visible page. */
function useLineVisible(line: HTMLElement | null): boolean {
  const [visible, setVisible] = useState(false);
  useEffect(() => {
    if (!line) {
      setVisible(false);
      return;
    }
    let inView = typeof IntersectionObserver === "undefined";
    const update = () => setVisible(inView && document.visibilityState === "visible");
    const observer = typeof IntersectionObserver === "undefined" ? null : new IntersectionObserver((entries) => {
      inView = entries.some((entry) => entry.isIntersecting);
      update();
    });
    observer?.observe(line);
    document.addEventListener("visibilitychange", update);
    update();
    return () => {
      observer?.disconnect();
      document.removeEventListener("visibilitychange", update);
    };
  }, [line]);
  return visible;
}

function MemoryBody({ project, actions }: { project: ProjectMemory; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const id = project.workspace_id;
  const busy = project.pending_action !== null;
  const [deleting, setDeleting] = useState(false);
  const { count: evicted, lineRef: evictedLine } = useEvictedCards(project, actions);
  const label = useShellStore((state) => catalogWorkspaces(state.rest).find((row) => row.id === id)?.label ?? id);
  // Every agent is past the usage limit: Hide AI is on but asks nothing until one is under it (D-06).
  const pastLimit = useShellStore((state) => {
    const refusal = state.rest?.status?.background_ai?.refusal;
    return refusal?.reason === "past_limit" && !refusal.using;
  });
  // Off for every project in Settings › Hide AI: this Project's own switch turns nothing on, so the tab says where instead of offering it.
  const offForAll = useShellStore((state) => state.rest?.status?.background_ai?.memory === false);
  const unavailable = project.unavailable;
  if (unavailable) {
    return (
      <div className="flex flex-col items-start gap-sm p-lg" data-memory={unavailable.reason}>
        <p className="break-keep text-caption text-subtle-foreground">{t(unavailable.reason === "unregistered" ? "memory.unregistered" : "memory.unreadable")}</p>
        {unavailable.reason === "unreadable" ? (
          <Button size="sm" variant="secondary" onClick={() => actions.memoryOpen(id)}>
            {t("memory.readAgain")}
          </Button>
        ) : null}
      </div>
    );
  }
  const count = project.rows.length;
  return (
    <div className="relative flex min-h-0 flex-1 flex-col" data-memory={project.enabled ? "on" : "off"}>
      <div className="flex min-h-0 flex-1 flex-col gap-lg overflow-auto p-lg">
        {project.enabled && project.analysis === "analyzing" ? (
          <span role="status" className="flex w-fit items-center gap-xxs rounded-sm border border-border px-xs text-micro text-subtle-foreground" data-memory-analysis="analyzing">
            <LoaderCircleIcon aria-hidden="true" className="size-(--size-icon-sm) animate-spin" />
            {t("memory.analyzing")}
          </span>
        ) : null}
        {offForAll ? (
          <div className="flex flex-wrap items-center gap-x-sm gap-y-xxs text-caption text-subtle-foreground" data-memory-off-for-all="true">
            <span className="break-keep">{t("hideAi.memoryOff")}</span>
            <Button variant="text-link" size="inline" onClick={() => actions.openSettings("hideAi")}>{t("hideAi.memoryOffOpen")}</Button>
          </div>
        ) : project.enabled ? null : (
          <div className="flex flex-col items-start gap-sm">
            <p className="break-keep text-caption text-subtle-foreground">{t("memory.disclosure")}</p>
            {project.consent_required ? <p className="break-keep text-caption text-subtle-foreground" data-memory-consent="required">{t("memory.reconsent")}</p> : null}
            {/* Memory alone is off while Hide AI is on: it turns on here or in ⚙ (PRD hide-ai-suggestions D-26). */}
            <Button size="sm" variant="outline" disabled={busy || project.unavailable !== null} onClick={() => actions.memoryAction(id, "enable")} data-memory-switch="off">
              {t("memory.turnOn")}
            </Button>
            {count > 0 ? (
              <Button variant="text-link" size="inline" className="text-caption" onClick={() => setDeleting(true)} data-memory-delete="link">
                {t("memory.deleteData")}
              </Button>
            ) : null}
          </div>
        )}
        {project.enabled && project.analysis === "ai_not_ready" ? (
          <div className="flex flex-col items-start gap-sm" data-memory-ai="not_ready">
            <p className="break-keep text-caption text-subtle-foreground">{t(pastLimit ? "memory.aiPastLimit" : "memory.aiNotReady")}</p>
            <Button size="sm" variant="outline" onClick={() => actions.openSettings("hideAi")}>
              <SettingsIcon aria-hidden="true" />
              {t("memory.openHideAi")}
            </Button>
          </div>
        ) : null}
        {project.enabled && project.capacity_reached ? <p className="break-keep text-caption text-warning">{t("memory.capacity")}</p> : null}
        {project.enabled && !project.capacity_reached && evicted > 0 ? <p ref={evictedLine} className="break-keep text-caption text-subtle-foreground" data-memory-evicted={evicted}>{t("memory.evicted", { count: evicted })}</p> : null}
        {project.enabled && memoryTabQuestions(project).length > 0 ? <Questions project={project} actions={actions} busy={busy} /> : null}
        {project.enabled ? <Cards project={project} actions={actions} busy={busy} /> : null}
        {project.enabled && project.archived?.length ? <Archived project={project} actions={actions} busy={busy} /> : null}
      </div>
      {project.forgotten !== null ? (
        <div className="pointer-events-none absolute inset-x-0 bottom-0 flex p-md">
          <div role="status" className="pointer-events-auto flex items-center gap-sm rounded-md bg-popover px-md py-xs text-caption text-foreground shadow-overlay" data-memory-forgotten={project.forgotten}>
            <span>{t("memory.forgotten", { card: cardName(project.forgotten) })}</span>
            <span aria-hidden="true" className="text-muted-foreground">·</span>
            <Button variant="text-link" size="inline" disabled={busy} className="gap-xxs font-medium text-foreground" onClick={() => actions.memoryAction(id, "undo", project.forgotten)}>
              <Undo2Icon aria-hidden="true" className="size-(--size-icon-sm)" />
              {t("memory.undo")}
            </Button>
          </div>
        </div>
      ) : null}
      <AlertDialog open={deleting} onOpenChange={setDeleting}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>{t("memory.delete.title", { project: label })}</AlertDialogTitle>
            <AlertDialogDescription>{t("memory.delete.body", { count })}</AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>{t("memory.delete.keep")}</AlertDialogCancel>
            <AlertDialogAction onClick={() => actions.memoryAction(id, "delete")} data-memory-delete="confirm">
              {t("memory.delete.confirm", { count })}
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </div>
  );
}

/** The switch, the analysis chip and the Hide AI chip. */
function Header({ project, actions, busy }: { project: ProjectMemory; actions: Actions; busy: boolean }) {
  const { t } = useInterfaceTranslation();
  const ai = useShellStore((state) => state.rest?.status?.background_ai ?? null);
  // The chip names the agent answering now: the listed one that stands in while Runs on cannot answer (B4).
  const answering = ai?.refusal?.using ?? ai?.provider ?? null;
  const provider = answering ? ai?.providers.find((row) => row.id === answering) ?? null : null;
  const switchId = `memory-switch-${project.workspace_id}`;
  const dim = project.enabled && project.analysis === "ai_not_ready";
  return (
    <div className="flex flex-col gap-sm">
      <div className="flex items-center gap-sm">
        <label htmlFor={switchId} className="text-body text-foreground">
          {t("memory.switch")}
        </label>
        {project.enabled && project.analysis === "analyzing" ? (
          <span role="status" className="flex items-center gap-xxs rounded-sm border border-border px-xs text-micro text-subtle-foreground" data-memory-analysis="analyzing">
            <LoaderCircleIcon aria-hidden="true" className="size-(--size-icon-sm) animate-spin" />
            {t("memory.analyzing")}
          </span>
        ) : null}
        <Switch
          id={switchId}
          className="ml-auto"
          checked={project.enabled}
          disabled={busy || project.unavailable !== null}
          onCheckedChange={(on) => actions.memoryAction(project.workspace_id, on ? "enable" : "disable")}
          data-memory-switch={project.enabled ? "on" : "off"}
        />
      </div>
      <span className={cn("flex w-fit items-center gap-xs rounded-sm bg-secondary px-xs py-xxs text-caption text-subtle-foreground", dim && "opacity-(--opacity-dimmed)")} data-memory-ai-chip={provider?.agent ?? "none"}>
        {provider ? <AgentLogo agent={provider.agent} /> : null}
        {provider ? t("memory.hideAi", { agent: provider.label }) : t("memory.hideAiOnly")}
      </span>
    </div>
  );
}

/** Same action and consent as Tools; only the settings owner can claim this read slot. */
export function MemorySettings({ project, actions, disabled }: { project: ProjectMemory; actions: Actions; disabled: boolean }) {
  const { t } = useInterfaceTranslation();
  const offForAll = useShellStore((state) => state.rest?.status?.background_ai?.memory === false);
  const failed = project.action_failure === "enable" || project.action_failure === "disable" ? project.action_failure : null;
  if (project.unavailable) return <div className="flex flex-col items-start gap-sm"><p role="alert" className="text-body text-muted-foreground">{t(project.unavailable.reason === "unregistered" ? "memory.unregistered" : "memory.unreadable")}</p><Button size="sm" variant="ghost" disabled={disabled} onClick={() => actions.memoryOpen(project.workspace_id)}>{t("memory.readAgain")}</Button></div>;
  if (project.loading) return <p role="status" className="text-body text-muted-foreground">{t("memory.reading")}</p>;
  return <div className="flex min-w-0 flex-col gap-sm"><Header project={project} actions={actions} busy={disabled || offForAll || project.pending_action !== null} />{offForAll ? <p className="break-words text-body text-muted-foreground" data-memory-off-for-all="true">{t("hideAi.memoryOff")}</p> : !project.enabled ? <p className="break-words text-body text-muted-foreground">{t("memory.disclosure")}</p> : null}{project.consent_required ? <p className="text-body text-muted-foreground">{t("memory.reconsent")}</p> : null}{project.pending_action !== null ? <p role="status" className="text-body text-muted-foreground">{t(project.preparing_hooks ? "projectSettings.memoryPreparing" : "projectSettings.pending")}</p> : null}{failed ? <div role="alert" className="flex flex-wrap items-center gap-sm"><p className="text-body text-destructive">{t("projectSettings.memoryFailed")}</p><Button size="sm" variant="ghost" disabled={disabled || project.pending_action !== null} onClick={() => actions.memoryAction(project.workspace_id, failed!)}>{t("projectSettings.retry")}</Button></div> : null}</div>;
}

/** `확인할 것` (PRD hide-ai-suggestions D-02; hide-ai-branch-first-apply D-12): whether a memory or the document it disagrees with is right, and the confirmed corrections checked for one batch. */
function Questions({ project, actions, busy }: { project: ProjectMemory; actions: Actions; busy: boolean }) {
  const { t } = useInterfaceTranslation();
  const confirmed = confirmedCorrections(project);
  const asking = memoryTabQuestions(project).filter((question): question is DocumentQuestion => question.kind === "docs_disagree" && question.document.authority !== "card_newer");
  const [choice, setChoice] = useState<{ project: string; overrides: Record<number, boolean> }>({ project: project.workspace_id, overrides: {} });
  const overrides = choice.project === project.workspace_id ? choice.overrides : {};
  const checked = checkedCorrections(project, overrides);
  const set = (changes: Record<number, boolean>) => setChoice({ project: project.workspace_id, overrides: { ...overrides, ...changes } });
  const rows = [...confirmed, ...asking];
  return (
    <section className="flex min-w-0 flex-col gap-sm" data-memory-questions="true">
      <h3 className="text-caption font-medium text-warning">{t("memory.questions")}</h3>
      {rows.map((question, index) => (
        <Question key={question.number} question={question} project={project} actions={actions} busy={busy} last={index === rows.length - 1} selected={checked.includes(question.number)} selectionDisabled={question.document.authority !== "card_newer" || (!checked.includes(question.number) && checked.length >= MEMORY_BATCH_LIMIT)} onSelect={() => set({ [question.number]: !checked.includes(question.number) })} />
      ))}
      {confirmed.length ? (
        <div className="flex flex-wrap items-center gap-sm border-t border-border pt-sm text-caption" data-memory-selection={checked.length}>
          <span className="min-w-0 flex-1 text-muted-foreground">{t("memory.batch.selected", { count: checked.length })}</span>
          {checked.length ? <Button size="sm" variant="ghost" disabled={busy} onClick={() => set(Object.fromEntries(confirmed.map((question) => [question.number, false])))}>{t("memory.batch.clear")}</Button> : null}
          <Button size="sm" disabled={busy || checked.length === 0} onClick={() => actions.memoryAction(project.workspace_id, "promote", null, checked)} data-memory-open-batch="true">{t("memory.batch.apply", { count: checked.length })}</Button>
        </div>
      ) : null}
    </section>
  );
}

/** A native button behind the read view makes the whole row one disclosure,
 * while sibling controls keep their own pointer and keyboard actions. */
function AskRow({ number, expanded, onToggle, children, className }: { number: number; expanded: boolean; onToggle: () => void; children: ReactNode; className?: string }) {
  const { t } = useInterfaceTranslation();
  return <div className="relative min-w-0">
    <RowOverlayButton aria-label={t(expanded ? "memory.collapse" : "memory.expand", { card: cardName(number) })} aria-expanded={expanded} onClick={onToggle} data-memory-row-toggle={number} />
    <div className={cn("pointer-events-none relative grid min-w-0 grid-cols-[auto_1fr] gap-x-sm gap-y-xs py-sm", className)}>{children}</div>
  </div>;
}

function AskChevron({ expanded }: { expanded: boolean }) {
  return <ChevronRightIcon aria-hidden="true" className={cn("size-(--size-icon-sm) shrink-0 text-muted-foreground", expanded && "rotate-90")} />;
}

/** A memory its document disagrees with: settle which is right, or, for a confirmed newer memory, see the sentence pair and check it for the batch. */
function Question({ question, project, actions, busy, last, selected, selectionDisabled, onSelect }: { question: DocumentQuestion; project: ProjectMemory; actions: Actions; busy: boolean; last: boolean; selected: boolean; selectionDisabled: boolean; onSelect: () => void }) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  const id = project.workspace_id;
  const { document } = question;
  const ask = document.authority === "ask";
  const expanded = project.expanded?.number === question.number ? project.expanded : null;
  const pair = document.document_sentence && document.replacement ? { document: document.document_sentence, replacement: document.replacement } : null;
  const said = [
    t("memory.docs.said"),
    document.operator_at_unix_ms === null ? t("memory.docs.unknownDate") : formatDateTime(language, document.operator_at_unix_ms, { year: "numeric", month: "short", day: "numeric" }),
    document.operator_line ? `"${document.operator_line}"` : t("memory.docs.sourceUnavailable"),
  ].join(" · ");
  return (
    <div className={cn("min-w-0", !last && "border-b border-border")} data-memory-question={question.kind} data-memory-card={question.number}>
      <AskRow number={question.number} expanded={!!expanded} onToggle={() => actions.memoryExpand(id, expanded ? null : question.number)}>
        <Checkbox className="pointer-events-auto mt-xxs" checked={selected} disabled={busy || selectionDisabled} onCheckedChange={onSelect} aria-label={t("memory.batch.select", { card: cardName(question.number) })} data-memory-select={question.number} />
        <div className="flex min-w-0 items-center gap-sm">
          <span className="shrink-0 font-mono text-caption text-muted-foreground">{cardName(question.number)}</span>
          <span className="min-w-0 flex-1 truncate text-body text-foreground" title={question.title}>{question.title}</span>
          {ask ? null : (
            <DropdownMenu>
              <DropdownMenuTrigger asChild>
                <Button className="pointer-events-auto" size="icon-sm" variant="ghost" aria-label={t("memory.docs.menu", { card: cardName(question.number) })} data-memory-row-menu={question.number}>
                  <MoreHorizontalIcon aria-hidden="true" />
                </Button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end">
                <DropdownMenuItem disabled={busy} onSelect={() => actions.memoryAction(id, "doc_right", question.number)} data-memory-dismiss={question.number}>{t("memory.docs.cardWrong")}</DropdownMenuItem>
              </DropdownMenuContent>
            </DropdownMenu>
          )}
        </div>
        {ask ? <p className="col-start-2 min-w-0 truncate text-caption text-muted-foreground" title={t("memory.docs.ask")}>{t("memory.docs.ask")}</p> : null}
        {pair && ask ? (
          <div className="col-start-2 flex min-w-0 flex-col gap-xxs text-caption" data-memory-sides="true">
            <p className="flex min-w-0 gap-xs"><span className="shrink-0 text-muted-foreground">{t("memory.docs.documentSide")}</span><span className="min-w-0 truncate text-foreground" title={pair.document}>{pair.document}</span></p>
            <p className="flex min-w-0 gap-xs"><span className="shrink-0 text-muted-foreground">{t("memory.docs.memorySide")}</span><span className="min-w-0 truncate text-foreground" title={pair.replacement}>{pair.replacement}</span></p>
          </div>
        ) : null}
        {pair && !ask ? (
          <div className="col-start-2 flex min-w-0 flex-col gap-xxs text-caption" data-memory-pair="true">
            <del className="line-clamp-2 break-words text-diff-removed" title={pair.document} data-memory-sentence="document">{pair.document}</del>
            <ins className="line-clamp-2 break-words text-diff-added no-underline" title={pair.replacement} data-memory-sentence="replacement">{pair.replacement}</ins>
          </div>
        ) : null}
        {ask ? null : <p className="col-start-2 min-w-0 truncate text-caption text-muted-foreground" title={said} data-memory-said={question.number}>{said}</p>}
        <div className="col-start-2 flex min-w-0 items-center gap-sm text-caption text-muted-foreground">
          {ask ? null : <DocumentName path={document.document} />}
          <span className="min-w-0 flex-1" />
          <Button variant="text" size="inline" className="pointer-events-auto" aria-expanded={!!expanded} onClick={() => actions.memoryExpand(id, expanded ? null : question.number)} data-memory-compare={question.number}>{t("memory.docs.compare")}</Button>
          <AskChevron expanded={!!expanded} />
        </div>
        {ask ? <div className="col-start-2 flex flex-wrap items-center gap-xs">
          <Button className="pointer-events-auto" size="sm" variant="outline" disabled={busy} onClick={() => actions.memoryAction(id, "card_right", question.number)} data-memory-promote={question.number}>{t("memory.docs.cardRight")}</Button>
          <Button className="pointer-events-auto" size="sm" variant="ghost" disabled={busy} onClick={() => actions.memoryAction(id, "doc_right", question.number)} data-memory-dismiss={question.number}>{t("memory.docs.docRight")}</Button>
        </div> : null}
      </AskRow>
      {expanded ? <div className="flex min-w-0 flex-col gap-sm pb-sm pl-lg">{expanded.document_comparison ? <DocumentCompare comparison={expanded.document_comparison} /> : <CardDetail card={expanded} project={project} actions={actions} busy={busy} />}</div> : null}
    </div>
  );
}

function DocumentName({ path }: { path: string }) {
  return <span className="min-w-0 truncate font-mono" title={path} data-memory-document="true">{path.split("/").at(-1) || path}</span>;
}

function DocumentCompare({ comparison }: { comparison: NonNullable<MemoryCard["document_comparison"]> }) {
  const { t, i18n } = useInterfaceTranslation();
  const date = (at: number | null) => at === null ? t("memory.docs.unknownDate") : formatDateTime(requireInterfaceLanguage(i18n.language), at, { year:"numeric", month:"short", day:"numeric" });
  return (
    <div className="flex min-w-0 flex-col gap-sm border-l border-border pl-sm text-caption" data-memory-comparison="true">
      <div><p className="flex min-w-0 items-center gap-xs text-muted-foreground"><DocumentName path={comparison.document} /><span className="shrink-0 whitespace-nowrap">· {date(comparison.document_at_unix_ms)}</span></p><p className="whitespace-pre-wrap break-words text-subtle-foreground">{comparison.document_text}</p></div>
      <div><p className="text-muted-foreground">{t("memory.humanSource")} · {date(comparison.operator_at_unix_ms)}</p><p className="whitespace-pre-wrap break-words text-subtle-foreground">{comparison.operator_text || t("memory.docs.sourceUnavailable")}</p></div>
    </div>
  );
}

function Cards({ project, actions, busy }: { project: ProjectMemory; actions: Actions; busy: boolean }) {
  const { t } = useInterfaceTranslation();
  const id = project.workspace_id;
  // The search is the Project's, shared by every window: only a local edit is
  // sent, and otherwise the field follows the accepted query, so two windows
  // never send each other's answer back.
  const shared = project.search?.query ?? "";
  const [query, setQuery] = useState(shared);
  const editing = useRef(false);
  useEffect(() => {
    // The core trims the words; a field that differs only by that keeps the
    // space the operator just typed.
    if (!editing.current) setQuery((current) => (current.trim() === shared ? current : shared));
  }, [shared]);
  useEffect(() => {
    if (!editing.current) return;
    const timer = window.setTimeout(() => {
      editing.current = false;
      if (query !== shared) actions.memorySearch(id, query);
    }, 220);
    return () => window.clearTimeout(timer);
  }, [actions, id, query, shared]);
  const cards = memoryCards(project);
  // Every card is already asked about above (a failed promotion of the
  // Project's one card): the list would be an empty search (design v7, 5).
  if (project.rows.length > 0 && cards.length === 0 && project.search === null) return null;
  const checking = project.analysis === "checking" || project.analysis === "check_budget_exhausted";
  const waiting = project.rows.some((row) => row.verifying);
  const noUsable = project.usable_cards === 0 && project.analysis !== "ai_not_ready" && (project.rows.length === 0 || waiting);
  return (
    <section aria-label={t("memory.cards")} className="flex flex-col gap-lg" data-memory-cards={project.rows.length}>
      {noUsable ? <MemoryEmpty project={project} /> : project.enabled && project.analysis !== "ai_not_ready" && (checking || waiting) ? <MemoryExplanation project={project} /> : null}
      {project.rows.length === 0 ? null : (
        <>
          <Input value={query} onChange={(event) => { editing.current = true; setQuery(event.target.value); }} placeholder={t("memory.search")} aria-label={t("memory.search")} start={<SearchIcon aria-hidden="true" />} data-memory-search="true" />
          {project.search && cards.length === 0 ? <p className="text-caption text-muted-foreground">{t("memory.noMatch")}</p> : null}
          {project.search ? (
            <ol className="flex flex-col">
              {cards.map((row) => (
                <CardRow key={row.number} row={row} project={project} actions={actions} busy={busy} />
              ))}
            </ol>
          ) : (
            memoryGroups(cards).map(({ group, rows }) => <CardGroup key={group} group={group} rows={rows} project={project} actions={actions} busy={busy} />)
          )}
        </>
      )}
    </section>
  );
}

/** One of the three things Memory holds, its first few cards and the rest folded. */
function CardGroup({ group, rows, project, actions, busy }: { group: MemoryGroup; rows: MemoryRow[]; project: ProjectMemory; actions: Actions; busy: boolean }) {
  const { t } = useInterfaceTranslation();
  const [all, setAll] = useState(false);
  const { shown, folded } = visibleCards(rows, project.expanded?.number ?? null, all);
  const title = t(`memory.group.${group}`);
  return (
    <section aria-label={title} className="flex flex-col" data-memory-group={group}>
      <h3 className="pb-xs text-caption font-medium text-muted-foreground">{title}</h3>
      <ol className="flex flex-col">
        {shown.map((row) => (
          <CardRow key={row.number} row={row} project={project} actions={actions} busy={busy} />
        ))}
      </ol>
      {folded > 0 ? (
        <Button variant="text" size="inline" className="gap-xs self-start text-caption" onClick={() => setAll(true)} data-memory-more={folded}>
          <ChevronRightIcon aria-hidden="true" className="size-(--size-icon-sm)" />
          {t("memory.more", { count: folded })}
        </Button>
      ) : null}
    </section>
  );
}

function MemoryEmpty({ project }: { project: ProjectMemory }) {
  const { t } = useInterfaceTranslation();
  // No memory yet: the owl says what Memory does and when it first reads.
  if (project.rows.length === 0) {
    return (
      <HideAiExplainer title={t("memory.empty.title")} steps={memorySteps(t)} data-memory-empty="true">
        <MemoryExplanation project={project} />
      </HideAiExplainer>
    );
  }
  return (
    <div className="flex flex-col gap-xs" data-memory-empty="true">
      <span className="flex items-center gap-xs text-body text-foreground">
        <SparklesIcon aria-hidden="true" className="size-(--size-icon-sm) text-muted-foreground" />
        {t("memory.unusable.title")}
      </span>
      <MemoryExplanation project={project} />
    </div>
  );
}

/** One shared reason above the list; only a running card gets its own mark. */
function MemoryExplanation({ project }: { project: ProjectMemory }) {
  const { t, i18n } = useInterfaceTranslation();
  const state = project.analysis;
  let message: string;
  if (state === "check_budget_exhausted") {
    if (project.check_resume_at_unix_ms === null) throw new Error("memory_check_reset_missing");
    const time = formatDateTime(requireInterfaceLanguage(i18n.language), project.check_resume_at_unix_ms, { month: "long", day: "numeric", hour: "numeric", minute: "2-digit" });
    message = t("memory.budget.body", { time });
  } else {
    message = t(state === "checking" ? "memory.checking.body" : project.rows.length > 0 ? "memory.pending.body" : "memory.empty.body");
  }
  return <p className="break-keep text-caption text-muted-foreground" data-memory-checks={project.enabled && (state === "checking" || state === "check_budget_exhausted" || project.rows.some((row) => row.verifying)) ? "true" : undefined}>{message}</p>;
}

/** Promotion states that already draw their own status line under a card. */
const STATUS_STATES: ReadonlySet<string | undefined> = new Set(["running", "pr_open", "unconfirmed"]);

function CardRow({ row, project, actions, busy }: { row: MemoryRow; project: ProjectMemory; actions: Actions; busy: boolean }) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  const open = project.expanded?.number === row.number;
  const merged = row.promotion?.state === "merged";
  const outdated = row.document_comparison?.authority === "outdated";
  const checking = project.analysis === "checking" && project.checking_card === row.number;
  const waiting = row.verifying && !checking && !STATUS_STATES.has(row.promotion?.state);
  const self = useRef<HTMLLIElement>(null);
  useEffect(() => {
    if (open) self.current?.scrollIntoView({ block: "nearest" });
  }, [open]);
  return (
    <li ref={self} className={cn("flex min-w-0 flex-col gap-xs border-t border-border py-sm", (merged || waiting || outdated) && !open && "opacity-(--opacity-dimmed)")} data-memory-card={row.number} data-memory-promotion={row.promotion?.state}>
      <button type="button" aria-expanded={open} title={cardName(row.number)} className="flex min-w-0 flex-col gap-xxs text-left" onClick={() => actions.memoryExpand(project.workspace_id, open ? null : row.number)}>
        <span className="line-clamp-2 break-keep text-body text-foreground">{row.title}</span>
        {outdated || merged ? null : <CardNote row={row} />}
      </button>
      {outdated ? <span className="flex w-full min-w-0 items-center gap-xs text-caption text-muted-foreground" data-memory-outdated={row.number}><span className="shrink-0 whitespace-nowrap">{t("memory.docs.outdated")} ·</span><DocumentName path={row.document_comparison!.document} />{row.document_comparison!.document_at_unix_ms ? <span className="shrink-0 whitespace-nowrap">· {formatDateTime(language, row.document_comparison!.document_at_unix_ms, { year:"numeric", month:"short", day:"numeric" })}</span> : null}</span> : null}
      {merged ? (
        <span className="flex flex-wrap items-center gap-x-sm gap-y-xxs text-caption text-muted-foreground">
          {row.promotion?.target_path ? (
            <span className="flex min-w-0 rounded-xs bg-secondary px-xxs"><DocumentName path={row.promotion.target_path} /></span>
          ) : row.promotion?.pr_number != null ? (
            // No file was named: the pull request it went in by.
            <PrMark state="merged" label={pullLabel({ number: row.promotion.pr_number, reference: row.promotion.pr_reference })} />
          ) : null}
          <span>{t("memory.merged")}</span>
        </span>
      ) : null}
      <PromotionStatus row={row} project={project} actions={actions} />
      {checking && !STATUS_STATES.has(row.promotion?.state) ? (
        // Quiet and alone: the operator has nothing to do (design 13).
        <span className="text-caption text-muted-foreground" data-memory-verifying={row.number}>
          <span className="whitespace-nowrap">{t("memory.verifying")}</span>
        </span>
      ) : null}
      {row.promotion?.state === "pr_open" && row.promotion.pr_number !== null ? (
        <span className="flex items-center gap-sm text-caption text-subtle-foreground">
          <Button variant="ghost" size="inline" disabled={!row.promotion.pr_url} aria-label={t("memory.openPr", { noun: t(pullHost({ number: row.promotion.pr_number, reference: row.promotion.pr_reference }).noun), number: row.promotion.pr_number })} onClick={() => row.promotion?.pr_url && actions.openSessionPullRequest({ workspace_id: project.workspace_id, number: row.promotion.pr_number!, url: row.promotion.pr_url, reference: row.promotion.pr_reference })}>
            <PrMark state="pending" label={pullLabel({ number: row.promotion.pr_number, reference: row.promotion.pr_reference })} />
          </Button>
          {t("memory.prOpen")}
        </span>
      ) : null}
      {open && project.expanded ? <CardDetail card={project.expanded} row={row} project={project} actions={actions} busy={busy} /> : null}
    </li>
  );
}

/** The one line under a card: why Memory holds it, in the operator's terms. */
function CardNote({ row }: { row: MemoryRow }) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  const habit = row.habit;
  const note = habit
    ? habit.quiet
      ? t("memory.note.habitQuiet")
      : habit.repeated
        ? t("memory.note.habitRepeated", { count: habit.repeated })
        : t(habit.given ? "memory.note.habitTold" : "memory.note.habitSeen", { count: habit.sessions })
    : row.asked_sessions
      ? t("memory.note.asked", { count: row.asked_sessions })
      : t("memory.note.decided", { date: formatDateTime(language, row.learned_at_unix_ms, { month: "long", day: "numeric" }) });
  return (
    <span className="flex flex-wrap gap-x-sm text-caption text-muted-foreground">
      <span className={cn(habit?.quiet && "text-success")} data-memory-note={row.number}>{note}</span>
      {row.stale ? <span className="whitespace-nowrap" data-memory-stale={row.number}>{t("memory.stale")}</span> : null}
    </span>
  );
}

function PromotionStatus({ row, project, actions }: { row: MemoryRow; project: ProjectMemory; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  // The read that could not answer is the project's host's, with its own program.
  const { name: host, program } = namedHost(useProjectHost(project.workspace_id));
  return <>
        {row.promotion?.state === "running" ? (
          <span className="flex min-w-0 items-center gap-xs text-caption text-subtle-foreground" data-memory-running={row.number}>
            <LoaderCircleIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 animate-spin" />
            <span className="shrink-0 whitespace-nowrap">{t("memory.running")}</span>
            {row.promotion.agent ? <span aria-hidden="true">·</span> : null}
            {row.promotion.agent ? (
              row.promotion.agent.pane_id ? (
                <button type="button" className="min-w-0 truncate font-mono underline underline-offset-4 hover:text-foreground" onClick={() => actions.openAgent(row.promotion!.agent!.pane_id!)}>
                  {row.promotion.agent.name}
                </button>
              ) : (
                <span className="min-w-0 truncate font-mono">{row.promotion.agent.name}</span>
              )
            ) : null}
          </span>
        ) : null}
        {row.promotion?.state === "unconfirmed" ? (
          // The agent is gone and the host cannot say whether its pull request
          // came; restoring the host's read settles it, so nothing here asks to act.
          <span className="flex min-w-0 items-center gap-xs text-caption text-muted-foreground" data-memory-unconfirmed={row.number}>
            <span className="shrink-0 whitespace-nowrap">{t("memory.unconfirmed")}</span>
            {row.promotion.github_failure && row.promotion.github_failure !== "no_github_remote" ? (
              <>
                <span aria-hidden="true">·</span>
                <span className="min-w-0 truncate">{t(`memory.github.${row.promotion.github_failure}`, { host, program })}</span>
              </>
            ) : null}
          </span>
        ) : null}
  </>;
}

/** A card in full, in place: what changed, the body, cited files, sources and Forget. */
function CardDetail({ card, row, project, actions, busy }: { card: MemoryCard; row?: MemoryRow; project: ProjectMemory; actions: Actions; busy: boolean }) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  const [previous, setPrevious] = useState(false);
  const humans = card.sources.filter((source) => source.human).length;
  const id = project.workspace_id;
  const rechecking = waitingRecheck(card);
  // A recheck ends in Hide AI's check, so the core refuses it while Hide AI is off (PRD memory-self-improve D-41).
  const aiOn = useShellStore((state) => { const ai = state.rest?.status?.background_ai; return ai ? ai.enabled && ai.chosen !== false : false; });
  return (
    <div className="flex flex-col gap-md pt-xs" data-memory-detail={card.number}>
      {row ? (
        <span className="flex flex-wrap items-center gap-x-sm gap-y-xxs text-caption text-muted-foreground" data-memory-facts={row.number}>
          <span className="font-mono">{cardName(row.number)}</span>
          <span className="rounded-xs bg-secondary px-xxs">{t(KIND[row.kind])}</span>
          {row.provided_session_count ? <span>{t("memory.provided", { count: row.provided_session_count })}</span> : null}
          {row.pull_count ? <span>{t("memory.pulled", { count: row.pull_count })}</span> : null}
          {row.habit ? null : <span>{t("memory.human", { count: row.human_source_count })}</span>}
          <span className="ml-auto shrink-0 whitespace-nowrap font-mono">{memoryTime(row.updated_at_unix_ms, language)}</span>
        </span>
      ) : null}
      {card.previous ? (
        <div className="flex flex-col gap-xs">
          <span className="text-caption text-muted-foreground">
            {t("memory.changed", { time: memoryTime(card.previous.changed_at_unix_ms, language) })}
            {" · "}
            <button type="button" aria-expanded={previous} className="underline underline-offset-4 hover:text-foreground" onClick={() => setPrevious(!previous)} data-memory-previous={card.number}>
              {t("memory.previous")}
            </button>
          </span>
          {previous ? (
            <div className="flex flex-col items-start gap-xs border-l border-border pl-sm">
              <p className="whitespace-pre-wrap break-words text-caption text-muted-foreground">{card.previous.body}</p>
              <Button size="sm" variant="outline" disabled={busy} onClick={() => actions.memoryAction(id, "undo", card.number)} data-memory-undo={card.number}>
                <Undo2Icon aria-hidden="true" />
                {t("memory.undo")}
              </Button>
            </div>
          ) : null}
        </div>
      ) : null}
      <p className="whitespace-pre-wrap break-keep text-body text-foreground">{card.body}</p>
      {card.document_comparison ? <DocumentCompare comparison={card.document_comparison} /> : null}
      {card.cited_paths.length > 0 ? (
        <div className="flex flex-col gap-xxs">
          <span className="text-caption text-muted-foreground">{t("memory.citedFiles")}</span>
          {card.cited_paths.map((path) => (
            <span key={path} className="flex items-center gap-xs font-mono text-caption text-foreground">
              <FileIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-muted-foreground" />
              <span className="min-w-0 truncate">{path}</span>
            </span>
          ))}
        </div>
      ) : null}
      {card.sources.length > 0 ? (
        <div className="flex flex-col gap-xxs">
          <span className="text-caption text-muted-foreground">{row?.habit ? t("memory.seenIn", { count: row.habit.sessions }) : t("memory.sources", { count: card.sources.length, human: humans })}</span>
          {card.sources.map((source, index) => (
            <span key={index} className="grid grid-cols-[auto_1fr_auto_auto] items-center gap-x-sm text-caption">
              <UserIcon aria-hidden="true" className={cn("size-(--size-icon-sm)", source.human ? "text-foreground" : "text-muted-foreground")} />
              <span className="min-w-0 truncate text-subtle-foreground">{source.provider_label}</span>
              <span className="font-mono text-muted-foreground">{source.at_unix_ms ? sourceTime(source.at_unix_ms, language) : ""}</span>
              <span className="text-foreground">{source.human ? t("memory.humanSource") : ""}</span>
              {source.note ? <span className="col-span-3 col-start-2 break-keep text-muted-foreground" data-memory-source-note="true">{source.note}</span> : null}
            </span>
          ))}
        </div>
      ) : null}
      {card.changes?.length ? <History card={card} project={project} actions={actions} busy={busy} /> : null}
      <div className="flex items-center justify-end gap-xs">
        {row?.habit ? null : rechecking ? (
          <span className="text-caption text-muted-foreground" data-memory-rechecking={card.number}>{t("memory.rechecking")}</span>
        ) : (
          <Button size="sm" variant="ghost" disabled={busy || !aiOn} title={aiOn ? undefined : t("memory.recheckNeedsAi")} onClick={() => actions.memoryAction(id, "recheck", card.number)} data-memory-recheck={card.number}>
            <RefreshCwIcon aria-hidden="true" />
            {t("memory.recheck")}
          </Button>
        )}
        <Button size="sm" variant="ghost" className="text-destructive hover:text-destructive" disabled={busy} onClick={() => actions.memoryAction(id, "forget", card.number)} data-memory-forget={card.number}>
          <Trash2Icon aria-hidden="true" />
          {t("memory.forget")}
        </Button>
      </div>
    </div>
  );
}

/** A recheck asked and not yet ended: its history row can still be taken back. */
function waitingRecheck(card: MemoryCard): boolean {
  return (card.changes ?? []).some((change) => change.kind === "recheck" && !change.undone && change.undo_blocked === null);
}

/** What Hide changed on a card by itself, each line with its Undo or why there is none (B21, B34). */
function History({ card, project, actions, busy }: { card: MemoryCard; project: ProjectMemory; actions: Actions; busy: boolean }) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  return (
    <div className="flex flex-col gap-xxs" data-memory-history={card.number}>
      <span className="text-caption text-muted-foreground">{t("memory.history")}</span>
      {(card.changes ?? []).map((change) => (
        <span key={change.id} className={cn("grid grid-cols-[1fr_auto_auto] items-baseline gap-x-sm text-caption", change.undone && "opacity-(--opacity-dimmed)")} data-memory-change={change.kind}>
          <span className="min-w-0 break-keep text-subtle-foreground">
            {changeText(change, t)}
            {change.kind === "recheck" && change.letters ? <span className="block text-muted-foreground">{t("memory.change.letters", { count: change.letters })}</span> : null}
            {change.kind === "recheck" && change.unreadable ? <span className="block text-muted-foreground" data-memory-unreadable={change.unreadable}>{t("memory.change.unreadable", { count: change.unreadable })}</span> : null}
            {!change.undone && change.undo_blocked ? <span className="block text-muted-foreground" data-memory-undo-blocked={change.undo_blocked}>{t(`memory.blocked.${change.undo_blocked}`)}</span> : null}
          </span>
          <span className="font-mono text-muted-foreground">{memoryTime(change.at_unix_ms, language)}</span>
          {change.undone ? (
            <span className="text-muted-foreground">{t("memory.change.undone")}</span>
          ) : change.undo_blocked ? (
            <span />
          ) : (
            <Button variant="text" size="inline" disabled={busy} className="gap-xxs" onClick={() => actions.memoryUndoChange(project.workspace_id, card.number, change.id)} data-memory-undo-change={change.id}>
              <Undo2Icon aria-hidden="true" className="size-(--size-icon-sm)" />
              {t("memory.undo")}
            </Button>
          )}
        </span>
      ))}
    </div>
  );
}

function changeText(change: MemoryChange, t: ReturnType<typeof useInterfaceTranslation>["t"]): string {
  switch (change.kind) {
    case "alias":
      return t("memory.change.alias", { aliases: change.aliases.join(", ") });
    case "merge":
      return t("memory.change.merge", { cards: change.cards.map(cardName).join(", ") });
    case "recheck":
      return t("memory.change.recheck", { who: t(change.by_agent ? "memory.change.recheckAgent" : "memory.change.recheckYou") });
    default:
      return t(`memory.change.${change.kind}`);
  }
}

/** Cards out of the hooks after 60 quiet days, folded under one line, each with 되살리기 (B22). */
function Archived({ project, actions, busy }: { project: ProjectMemory; actions: Actions; busy: boolean }) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  const [open, setOpen] = useState(false);
  const archived = project.archived ?? [];
  const Icon = open ? ChevronDownIcon : ChevronRightIcon;
  return (
    <section aria-label={t("memory.archived", { count: archived.length })} className="flex flex-col gap-sm" data-memory-archived={archived.length}>
      <Button variant="text" size="inline" aria-expanded={open} className="gap-xs self-start text-caption" onClick={() => setOpen(!open)}>
        <Icon aria-hidden="true" className="size-(--size-icon-sm)" />
        {t("memory.archived", { count: archived.length })}
      </Button>
      {open ? (
        <>
          <p className="break-keep text-caption text-muted-foreground">{t("memory.archivedHint")}</p>
          <ol className="flex flex-col">
            {archived.map((card) => (
              <li key={card.number} className="grid grid-cols-[auto_1fr_auto_auto] items-center gap-x-sm px-xs py-xs" data-memory-archived-card={card.number}>
                <span className="font-mono text-caption text-muted-foreground">{cardName(card.number)}</span>
                <span className="min-w-0 truncate text-body text-subtle-foreground" title={card.title}>{card.title}</span>
                <span className="whitespace-nowrap font-mono text-caption text-muted-foreground">{memoryTime(card.archived_at_unix_ms, language)}</span>
                <Button size="sm" variant="ghost" disabled={busy} onClick={() => actions.memoryAction(project.workspace_id, "revive", card.number)} data-memory-revive={card.number}>
                  <ArchiveRestoreIcon aria-hidden="true" />
                  {t("memory.revive")}
                </Button>
              </li>
            ))}
          </ol>
        </>
      ) : null}
    </section>
  );
}
