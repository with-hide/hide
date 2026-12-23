// The Overview PR part over invented open pull requests: agent-opened,
// external contributor, bot, review-requested, failing, pending, mergeable and
// draft states, plus `gh=<refusal>` and `host=gitlab` variants. No read or
// write leaves the page.
import { useLayoutEffect, useMemo, useState } from "react";
import { createActions } from "../actions";
import { OverviewPrs } from "../PrList";
import { TooltipProvider } from "../components/ui/tooltip";
import { useFollowInterfaceLanguage } from "../i18n/translator";
import { requireInterfaceLanguage } from "../i18n/locale";
import { overviewPrModel, type OverviewPrFilter } from "../prWork";
import { isGhRefusal } from "../githubFailure";
import type { GithubFailureCategory, PullRequest } from "../snapshot";
import { useShellStore } from "../store";
import { useUiStore } from "../ui";
import { AT, applyReview, GITLAB, gitlabReference, reviewPlace } from "./PrCardScene";
import { REFERENCE_FOLDS, sidebarScene } from "./sceneData";

type RowSpec = {
  number: number;
  title: string;
  state: PullRequest["state"];
  checks: PullRequest["checks"];
  review: string | null;
  author: string;
  mine: boolean;
  bot?: boolean;
  asked?: "none" | "direct" | "team";
  draft?: boolean;
  agentIndex?: number;
};

const ROWS: RowSpec[] = [
  { number: 4171, title: "fix: show the keyboard pane by depth, not a lime border", state: "mergeable", checks: "passing", review: "approved", author: "you", mine: true, agentIndex: 0 },
  { number: 4179, title: "chore: morning safety net reads the nightly canary", state: "pending", checks: "pending", review: null, author: "you", mine: true, agentIndex: 1 },
  { number: 3589, title: "feat: pin sessions at the top of a project", state: "pending", checks: "passing", review: "no-reviewer", author: "외부 기여자", mine: false, asked: "direct" },
  { number: 4152, title: "build(deps): bump 18 cargo dependencies", state: "failed", checks: "failed", review: null, author: "dependabot", mine: false, bot: true },
  { number: 4174, title: "feat: sidebar sections can move, fold and hide", state: "draft", checks: "none", review: null, author: "you", mine: true, draft: true, agentIndex: 2 },
  { number: 4166, title: "docs: explain how the Overview PR list works", state: "mergeable", checks: "passing", review: "partial", author: "teammate", mine: false, asked: "direct" },
  { number: 4180, title: "refactor: move PR list into Overview", state: "pending", checks: "pending", review: null, author: "you", mine: true },
];

export function PrListScene({ params }: { params: URLSearchParams }) {
  useFollowInterfaceLanguage(requireInterfaceLanguage(params.get("lang") ?? "ko"));
  const theme = params.get("theme") === "light" ? "light" : "dark";
  const initialFilter = (params.get("filter") as OverviewPrFilter | null) ?? "all";
  const [filter, setFilter] = useState<OverviewPrFilter>(initialFilter);
  const fixture = useMemo(() => {
    const base = sidebarScene("reference", REFERENCE_FOLDS, AT);
    const project = base.rest.navigator!.workspaces!.find((row) => row.id === "hide")!;
    const checkout = project.checkouts[0]!;
    const gitlab = params.get("host") === "gitlab";
    checkout.github = {
      available: true,
      loading: false,
      stale: params.get("stale") === "1",
      failure_category: null,
      last_success_at_unix_ms: AT - 180_000,
      unread_queries: params.get("unread") === "reviews" ? ["merge_queue", "reviews"] : [],
      repository: { name: gitlab ? "gitlab.com/example/hide" : "example/hide", url: gitlab ? "https://gitlab.com/example/hide" : "https://github.com/example/hide" },
      host: null, ...(gitlab ? { host: GITLAB } : {}),
    };
    const refusal = params.get("gh") as GithubFailureCategory | null;
    if (isGhRefusal(refusal)) {
      for (const one of project.checkouts) one.github = { available: false, loading: false, stale: false, failure_category: refusal, last_success_at_unix_ms: null, unread_queries: [], host: null };
    }
    const pulls: PullRequest[] = ROWS.map((row, index) => {
      const pr: PullRequest = {
        number: row.number,
        title: row.title,
        url: `https://github.com/example/hide/pull/${row.number}`,
        badge: row.asked && row.asked !== "none" ? "review" : "open",
        state: row.state,
        is_draft: row.draft === true,
        review: row.review === "approved" ? "approved" : row.review === "no-reviewer" ? "review_required" : null,
        checks: row.checks,
        head_branch: `feat/${row.number}`,
        base_branch: "main",
        closing_issues: [],
        created_at_unix_ms: AT - 86_400_000,
        updated_at_unix_ms: AT - (index + 1) * 600_000,
        work: {
          author: row.author,
          author_is_bot: row.bot === true,
          mine: row.mine,
          merge_state: row.state === "mergeable" ? "clean" : "blocked",
          review_requests: [],
          asked_of_me: row.asked ?? "none",
          failed_checks: row.state === "failed" ? [{ name: "ci", url: null }] : [],
          pending_checks: row.checks === "pending" ? 1 : 0,
          queue: { state: "not_queued" },
          review_requested_at_unix_ms: null, reviewers: null, reviewers_more: 0, required_approvals: null,
        }, merged_at_unix_ms: null, reference: null,
      };
      if (gitlab) {
        pr.reference = gitlabReference(row.number);
        pr.url = pr.reference.url;
      }
      if (row.review) applyReview(pr, row.review);
      pr.state = row.draft ? "draft" : row.state;
      pr.checks = row.checks;
      if (params.get("unread") === "reviews") { pr.work!.reviewers = null; pr.work!.required_approvals = null; }
      return pr;
    });
    project.pull_requests = pulls;
    const rows = ROWS.filter((row) => row.mine || row.asked || row.bot).map((row) => {
      const placed = row.draft
        ? { group: "drafts" as const, reason: { kind: "draft" as const, since_unix_ms: AT - 86_400_000 } }
        : row.state === "failed"
          ? { group: "blocked" as const, reason: { kind: "failed" as const, name: "ci", count: 1 } }
          : row.checks === "pending"
            ? { group: "waiting" as const, reason: { kind: "ci" as const, count: 1 } }
            : row.asked && row.asked !== "none"
              ? { group: "needs_you" as const, reason: { kind: "review" as const, name: row.author, since_unix_ms: AT - 3_600_000 } }
              : reviewPlace(row.review ?? "not-required");
      const agent = row.agentIndex !== undefined ? base.agents[row.agentIndex] ?? null : null;
      return {
        number: row.number,
        group: placed.group,
        fold: null,
        reason: placed.reason,
        agents: agent ? [{ pane_id: agent.pane_id, occurrence: 0 }] : [],
        by_agent: row.mine,
        agent_pane: agent?.pane_id ?? null,
        checkout_id: row.mine ? checkout.id : null,
        checkout_ids: row.mine ? [checkout.id] : [],
        issue: null,
      };
    });
    const groups = (["needs_you", "working", "blocked", "waiting", "drafts"] as const)
      .map((group) => ({ group, numbers: rows.filter((row) => row.group === group).map((row) => row.number) }))
      .filter((group) => group.numbers.length > 0);
    project.agent_scope!.prs = { rows, groups, needs_you: rows.filter((row) => row.group === "needs_you").length };
    return { base, project, model: overviewPrModel([{ workspace: project, agents: base.agents, device: null }], AT) };
  }, [params]);
  const actions = useMemo(() => createActions(() => true), []);
  useLayoutEffect(() => {
    useShellStore.setState({ rest: fixture.base.rest, agents: fixture.base.agents, connection: "live" });
    useUiStore.setState({ screen: { kind: "main" } });
    document.documentElement.classList.toggle("dark", theme === "dark");
    document.documentElement.classList.toggle("light", theme === "light");
    document.documentElement.style.setProperty("--interface-scale", params.get("scale") ?? "1");
  }, [fixture, theme, params]);
  return (
    <TooltipProvider>
      <div style={{ width: Number(params.get("width") ?? 880) }} className="flex h-full min-w-0 flex-col bg-background text-foreground" data-gallery-scene="pr-list">
        <OverviewPrs model={fixture.model} actions={actions} project={fixture.project} showProject={false} filter={filter} onFilterChange={setFilter} />
      </div>
    </TooltipProvider>
  );
}
