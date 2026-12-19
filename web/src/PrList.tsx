import { ArrowUpRightIcon, EllipsisIcon, ExternalLinkIcon, TriangleAlertIcon } from "lucide-react";
import { hostRepository, namedHost, offers, projectActionHost, projectHost, pullHost, pullLabel, pullWords } from "./codeHost";
import { useMemo, useState, type KeyboardEvent, type MouseEvent } from "react";
import type { Actions } from "./actions";
import { lineTone, markTone, rowLine } from "./agentRow";
import { AgentMessagePopover } from "./AgentMessagePopover";
import { CheckoutCardHint } from "./components/pr-card";
import { PrMark } from "./components/pr-mark";
import { StatusMark } from "./components/status-mark";
import { Button } from "./components/ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "./components/ui/dropdown-menu";
import { RowOverlayButton } from "./components/ui/row-button";
import { ToggleGroup, ToggleGroupItem } from "./components/ui/toggle-group";
import { Hint } from "./components/ui/tooltip";
import { useInterfaceTranslation } from "./i18n/client";
import { type GhRefusal } from "./githubFailure";
import { holdsCommandKey } from "./host";
import { cn } from "./lib/utils";
import { checkoutCard, pullRequestCard } from "./projects";
import { PR_LOOK } from "./prMark";
import { ReasonLine } from "./prReason";
import {
  blockedLines,
  opensCard,
  OVERVIEW_PR_FILTERS,
  overviewPrEntries,
  readingWarning,
  type OverviewPrEntry,
  type OverviewPrFilter,
  type OverviewPrModel,
} from "./prWork";
import { prReview } from "./prReview";
import { ReviewerMarks } from "./PrReviewers";
import { IssuePicker } from "./PrLinks";
import { beginAgentDrag } from "./agentReference";
import type { HostDeclaration, Workspace } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";

// The Overview's PR part (mission-170): every open pull request of the scoped
// project(s), others' included, filtered by four chips (`리뷰 기다림`,
// `에이전트가 연 것`, `다른 사람`, `전체`). Each row carries its PR mark,
// number, title, who holds it, and state; hovering opens its PR card preview
// (`CheckoutCardHint`), pressing opens the PR card on the desk, and an
// unreadable host keeps its reason line.

/** Stops a control's click from also activating the underlying row button. */
function own(handler: (event: MouseEvent) => void) {
  return (event: MouseEvent) => {
    event.stopPropagation();
    handler(event);
  };
}

/** The host the read card of `workspaceId`'s pull request `number` declared, if one was read. */
type CardHosts = (workspaceId: string, number: number) => HostDeclaration | null | undefined;

export function OverviewPrs({
  model,
  actions,
  project,
  showProject,
  filter: controlledFilter,
  onFilterChange,
}: {
  model: OverviewPrModel;
  actions: Actions;
  /** The single scoped project when narrowed, or null for every project of the device. */
  project: Workspace | null;
  /** True when listing pull requests across multiple projects. */
  showProject: boolean;
  /** Optional controlled filter (used by gallery scenes); defaults to `useUiStore`'s `overview.prFilter`. */
  filter?: OverviewPrFilter;
  onFilterChange?: (next: OverviewPrFilter) => void;
}) {
  const { t } = useInterfaceTranslation();
  const storedFilter = useUiStore((s) => s.overview.prFilter);
  const filter = controlledFilter ?? storedFilter;
  const setFilter = (next: OverviewPrFilter) => {
    if (onFilterChange) onFilterChange(next);
    else useUiStore.getState().setOverview({ prFilter: next });
  };
  const cards = useShellStore((state) => state.rest?.pr_work?.cards);
  const cardHosts = useMemo<CardHosts>(() => {
    const hosts = new Map((cards ?? []).map((card) => [`${card.workspace_id}#${card.number}`, card.host] as const));
    return (workspaceId, number) => hosts.get(`${workspaceId}#${number}`);
  }, [cards]);

  const { reading } = model;
  const staleText = readingWarning(reading, t);
  const isReading = reading.state === "reading" && model.counts.all === 0;
  const shown = useMemo(() => overviewPrEntries(model, filter), [model, filter]);
  const repo = project ? hostRepository(project) : null;
  const host = project ? namedHost(projectHost(project)) : null;

  const keys = (event: KeyboardEvent<HTMLUListElement>) => {
    if (event.metaKey || event.ctrlKey || event.altKey) return;
    const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : null;
    if (step === null && event.key !== "Home" && event.key !== "End") return;
    const items = [...event.currentTarget.querySelectorAll<HTMLElement>("[data-pr-focus]")];
    const index = items.indexOf((event.target as HTMLElement).closest<HTMLElement>("[data-pr-focus]") as HTMLElement);
    const next = event.key === "Home" ? items[0] : event.key === "End" ? items.at(-1) : items[Math.max(0, Math.min(items.length - 1, index + (step ?? 0)))];
    if (next) {
      event.preventDefault();
      next.focus();
      next.scrollIntoView({ block: "nearest" });
    }
  };

  const countText = reading.state === "blocked"
    ? (project?.label ?? "")
    : isReading
      ? t("projectTool.sidebar.prsLoading")
      : project
        ? t("overviewRedesign.prsProjectOpenCount", { project: project.label, count: model.counts.all })
        : t("overviewRedesign.prsOpenCount", { count: model.counts.all });

  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col gap-md p-lg" data-overview-prs="true">
      <div className="flex shrink-0 flex-wrap items-baseline justify-between gap-sm" data-prs-header="true">
        <div className="flex min-w-0 items-baseline gap-sm">
          <h2 className="text-title font-semibold text-foreground">{t("overviewRedesign.prs")}</h2>
          {countText ? (
            <span className="truncate text-caption tabular-nums text-muted-foreground" data-prs-total={isReading || reading.state === "blocked" ? undefined : model.counts.all}>
              {countText}
            </span>
          ) : null}
        </div>
        {repo && host ? (
          <Button
            variant="text"
            size="inline"
            className="gap-xxs text-caption text-muted-foreground hover:text-foreground"
            onClick={() => actions.openLink(repo.url, true)}
            data-prs-host-link="true"
          >
            {host.name}
            <ArrowUpRightIcon aria-hidden="true" className="size-(--size-icon-sm)" />
          </Button>
        ) : null}
      </div>

      {staleText ? (
        <p role="status" className="flex shrink-0 items-center gap-xs text-caption text-warning" data-prs-stale="true">
          <TriangleAlertIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" />
          <span>{staleText}</span>
        </p>
      ) : null}

      {reading.state === "blocked" ? (
        <GithubLine category={reading.category} lines={blockedLines(reading, t)} actions={actions} />
      ) : model.projects === 0 ? (
        <p className="text-caption text-muted-foreground" data-prs-view="no-remote">{t("prs.noRemote")}</p>
      ) : isReading ? (
        <div className="flex flex-col gap-xs" role="status" aria-label={t("work.reading")} data-prs-view="reading">
          {[0, 1, 2].map((index) => (
            <span key={index} className="block h-(--size-control-lg) rounded-sm bg-muted" data-pr-skeleton={index} />
          ))}
        </div>
      ) : (
        <div className="flex min-h-0 min-w-0 flex-1 flex-col gap-md" data-prs-view="board">
          <ToggleGroup
            type="single"
            variant="tint"
            value={filter}
            onValueChange={(value) => {
              const next = OVERVIEW_PR_FILTERS.find((item) => item === value);
              if (next) setFilter(next);
            }}
            aria-label={t("overviewRedesign.prsFilter")}
            data-prs-filters={filter}
          >
            {OVERVIEW_PR_FILTERS.map((id) => (
              <ToggleGroupItem
                key={id}
                value={id}
                variant="tint"
                size="sm"
                className="px-sm"
                data-prs-filter={id}
                data-prs-filter-count={model.counts[id]}
              >
                <span>{t(`overviewRedesign.prsChip.${id}`)}</span>
                {id !== "all" ? <span className="tabular-nums opacity-(--opacity-secondary)">{model.counts[id]}</span> : null}
              </ToggleGroupItem>
            ))}
          </ToggleGroup>

          {model.counts.all === 0 ? (
            <p className="py-md text-caption text-muted-foreground" data-prs-empty="none">{t("work.empty.none")}</p>
          ) : shown.length === 0 ? (
            <div className="flex flex-col items-start gap-sm py-md text-caption text-muted-foreground" data-prs-empty="filter">
              <p>{t("overviewRedesign.prsEmptyFilter")}</p>
              <Button variant="secondary" size="sm" onClick={() => setFilter("all")} data-prs-filter-reset="true">
                {t("overviewRedesign.prsShowAll")}
              </Button>
            </div>
          ) : (
            <ul className="flex min-w-0 flex-col divide-y divide-border overflow-hidden rounded-lg border border-border bg-card" role="list" onKeyDown={keys}>
              {shown.map((entry) => (
                <OverviewPrRow key={entry.key} entry={entry} actions={actions} showProject={showProject} cardHosts={cardHosts} />
              ))}
            </ul>
          )}
        </div>
      )}
    </div>
  );
}

/**
 * One open pull request row: its PR mark and number, title, who holds it
 * (agent or author), optional reviewers, semantic state word, and hover actions.
 * Hovering/focusing opens the PR hover card (`CheckoutCardHint`); pressing
 * opens the PR card on the desk (⌘-click / ⌘↵ opens the host page).
 */
function OverviewPrRow({
  entry,
  actions,
  showProject,
  cardHosts,
}: {
  entry: OverviewPrEntry;
  actions: Actions;
  showProject: boolean;
  cardHosts: CardHosts;
}) {
  const { t } = useInterfaceTranslation();
  const devices = useShellStore((state) => state.rest?.navigator?.devices);
  const { pr, project, row } = entry;
  const [linking, setLinking] = useState(false);
  const github = () => actions.openPullRequest(pr.url, project.device_id, true);
  const canCard = opensCard(project, devices);
  const checkoutId = activeCheckout(entry);
  const open = () => (canCard ? actions.openPrCard(project.id, pr.number, checkoutId) : github());
  const review = prReview(pr);
  const checkout = checkoutId ? project.checkouts.find((candidate) => candidate.id === checkoutId) ?? null : null;
  const hoverCard = useMemo(
    () => (checkout && checkout.pull_request?.number === pr.number ? checkoutCard(project, checkout, Date.now(), t) : pullRequestCard(pr, t)),
    [checkout, project, pr, t],
  );
  const label = t("work.row.open", { ...pullWords(pr), title: pr.title });

  return (
    <li className="group/pr-row relative flex min-w-0 items-center transition-colors hover:bg-accent focus-within:bg-accent" data-pr={pr.number} data-pr-project={project.id}>
      <CheckoutCardHint
        card={hoverCard}
        description={label}
        side="bottom"
        onOpenPullRequest={(url, external) => actions.openPullRequest(url, project.device_id, external)}
        onShowPullRequestRow={canCard ? (number) => actions.openPrCard(project.id, number, checkoutId) : undefined}
      >
        <RowOverlayButton
          hover={false}
          data-pr-focus="row"
          data-pr-row={pr.number}
          aria-label={label}
          className="rounded-none"
          onClick={(event) => (holdsCommandKey(event) ? github() : open())}
          onKeyDown={(event) => {
            if (event.key === "Enter" && holdsCommandKey(event)) {
              event.preventDefault();
              github();
            }
          }}
        />
      </CheckoutCardHint>

      <div className="pointer-events-none relative flex min-h-(--size-control-lg) min-w-0 flex-1 flex-wrap items-center gap-x-md gap-y-xxs px-md py-sm">
        <PrMark state={pr.state} label={pullLabel(pr)} />
        <span className="min-w-0 flex-1 truncate text-body font-medium text-foreground" data-pr-title={pr.number}>
          {pr.title}
        </span>
        {showProject ? (
          <span className="max-w-(--size-panel-min) shrink-0 truncate rounded-xs bg-secondary px-xs text-micro text-muted-foreground" data-pr-project-name={project.id}>
            {entry.device ? `${entry.device} · ${project.label}` : project.label}
          </span>
        ) : null}
        <Holder entry={entry} actions={actions} />
        {review ? <ReviewerMarks review={review} /> : null}
        {row ? (
          <ReasonLine reason={row.reason} group={row.group} className="shrink-0 text-caption" />
        ) : (
          <span className={cn("shrink-0 text-caption font-medium", PR_LOOK[pr.state].tone)} data-pr-state-label={pr.state}>
            {t(`agentSessions.pr.${pr.state}`)}
          </span>
        )}
        <RowActions entry={entry} cardHosts={cardHosts} actions={actions} linking={linking} onLinking={setLinking} />
      </div>
    </li>
  );
}

/** The checkout a row asks the card to open in, when the PR is linked to one. */
function activeCheckout(entry: OverviewPrEntry): string | undefined {
  return entry.row?.checkout_ids[0] ?? entry.row?.checkout_id ?? entry.project.checkouts.find((candidate) => candidate.pull_request?.number === entry.pr.number)?.id ?? undefined;
}

/** Who holds the pull request: its live/linked agent (opening its pane on press), or its author when no agent holds it. */
function Holder({ entry, actions }: { entry: OverviewPrEntry; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const { agents, pr } = entry;
  const lead = agents[0];
  if (lead) {
    const said = rowLine(lead);
    return (
      <span className="pointer-events-auto relative flex max-w-(--size-panel-min) shrink-0 items-center gap-xs" data-pr-holder="agent" data-pr-agents={agents.length}>
        <AgentMessagePopover
          agent={lead}
          place={pr.head_branch ?? ""}
          fallback={said?.text ?? lead.identity_label}
          tone={said ? lineTone(said, lead) : "text-muted-foreground"}
          onOpen={() => actions.openAgent(lead.pane_id)}
        >
          <Button
            variant="text"
            size="inline"
            aria-label={t("work.row.agent", { name: lead.identity_label })}
            className="min-w-0 max-w-full gap-xs text-caption text-muted-foreground hover:text-foreground"
            onClick={own(() => actions.openAgent(lead.pane_id))}
            draggable
            onDragStart={(event) => beginAgentDrag(lead, event)}
            data-pr-agent={lead.pane_id}
          >
            <StatusMark mark={lead.mark} className={markTone(lead)} />
            <span className="min-w-0 truncate">{lead.identity_label}</span>
          </Button>
        </AgentMessagePopover>
        {agents.length > 1 ? <span className="shrink-0 font-mono text-micro text-muted-foreground">+{agents.length - 1}</span> : null}
      </span>
    );
  }
  const author = pr.work?.author;
  if (!author) return null;
  return (
    <span className="max-w-(--size-panel-min) shrink-0 truncate text-caption text-muted-foreground" data-pr-holder="author" data-pr-author={author}>
      {author}
    </span>
  );
}

/** Hover/focus actions for a PR row: external host link and `⋯` menu (delegate, link/new issue, open on host, copy branch name). Kept uniform width so every row's state column lines up cleanly. */
function RowActions({
  entry,
  cardHosts,
  actions,
  linking,
  onLinking,
}: {
  entry: OverviewPrEntry;
  cardHosts: CardHosts;
  actions: Actions;
  linking: boolean;
  onLinking: (open: boolean) => void;
}) {
  const { t } = useInterfaceTranslation();
  const { pr, project, row } = entry;
  const checkout = row?.checkout_id ? project.checkouts.find((candidate) => candidate.id === row.checkout_id) ?? null : null;
  const folderGone = checkout !== null && (!checkout.exists || checkout.worktree?.missing === true);
  const worktree = checkout?.is_worktree === true && checkout.is_primary !== true;
  const local = project.tasks?.source?.kind === "local";
  const host = projectActionHost(project, cardHosts(project.id, pr.number));
  const hasIssue = row !== null ? row.issue !== null : (pr.closing_issues?.length ?? 0) > 0;
  const linkable = !hasIssue && offers(host, "issues") && (!local || (worktree && !folderGone));
  const handover = offers(host, "handover");
  const delegate = () => useUiStore.getState().setWorkspaceDialog({ kind: "pr_delegate", workspaceId: project.id, prNumber: pr.number });

  return (
    <span
      className="pointer-events-auto flex shrink-0 items-center gap-xxs opacity-0 transition-opacity group-focus-within/pr-row:opacity-100 group-hover/pr-row:opacity-100 has-data-[state=open]:opacity-100"
      data-pr-actions="default"
    >
      <Hint label={t("prList.gitHubHint", pullWords(pr))}>
        <Button variant="row-action" size="icon-xs" aria-label={pullHost(pr).name} onClick={own(() => actions.openPullRequest(pr.url, project.device_id, true))} data-pr-github={pr.number}>
          <ExternalLinkIcon aria-hidden="true" />
        </Button>
      </Hint>
      <IssuePicker number={pr.number} project={project} open={linking} onOpenChange={onLinking}>
        <span className="inline-flex">
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <Button variant="row-action" size="icon-xs" aria-label={t("prList.actions")} onClick={(event) => event.stopPropagation()} data-pr-menu={pr.number}>
                <EllipsisIcon aria-hidden="true" />
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" onClick={(event) => event.stopPropagation()}>
              {handover ? <DropdownMenuItem onSelect={delegate} data-pr-menu-delegate="true">{t("prList.delegate")}</DropdownMenuItem> : null}
              {linkable ? <DropdownMenuItem onSelect={() => onLinking(true)} data-pr-menu-link="true">{t("prList.linkIssue")}</DropdownMenuItem> : null}
              {linkable ? <DropdownMenuItem onSelect={() => useUiStore.getState().setWorkspaceDialog({ kind: "pr_new_issue", workspaceId: project.id, prNumber: pr.number })} data-pr-menu-new-issue="true">{t("prList.newIssue")}</DropdownMenuItem> : null}
              <DropdownMenuItem onSelect={() => actions.openPullRequest(pr.url, project.device_id, true)} data-pr-menu-github="true">{t("work.card.github", pullWords(pr))}</DropdownMenuItem>
              <DropdownMenuItem onSelect={() => void actions.copyText(pr.head_branch ?? "", "branch name")} data-pr-menu-copy="true">{t("prList.copyBranch")}</DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </span>
      </IssuePicker>
    </span>
  );
}

/** The host's program is not installed, too old or not signed in: one line per host and where to fix it. */
function GithubLine({ category, lines, actions }: { category: GhRefusal; lines: string[]; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  return (
    <div className="flex flex-col items-start gap-sm py-md text-caption text-muted-foreground" data-prs-view="blocked" data-prs-gh={category}>
      {lines.map((line) => <p key={line}>{line}</p>)}
      <Button variant="secondary" size="sm" onClick={() => actions.openSettings("github")} data-prs-open-settings="true">{t("work.gh.settings")}</Button>
    </div>
  );
}
