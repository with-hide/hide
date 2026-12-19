// @vitest-environment jsdom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterAll, afterEach, describe, expect, it, vi } from "vitest";
import { emptyScope } from "../test/legacyAgentScope";
import { legacyAgentRow } from "../test/legacyAgentRow";
import { createActions } from "./actions";
import { TooltipProvider } from "./components/ui/tooltip";
import { clientI18n } from "./i18n/translator";
import { OverviewPrs } from "./PrList";
import { overviewPrEntries, overviewPrModel, type OverviewPrFilter } from "./prWork";
import type { AgentRow, Checkout, HostDeclaration, PullRequest, SnapshotRest, Workspace } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";

const browserCanvas = vi.hoisted(() => {
  const original = HTMLCanvasElement.prototype.getContext;
  HTMLCanvasElement.prototype.getContext = () => null;
  return { restore: () => { HTMLCanvasElement.prototype.getContext = original; } };
});
afterAll(() => browserCanvas.restore());

const GITHUB: HostDeclaration = {
  key: "github", name: "GitHub",
  operations: ["merge", "update_branch", "edit_body", "merge_proof", "base_policy", "commit_checks", "failed_log", "by_number", "handover", "issues", "search", "watch"],
  access: { program: "gh", minimum_version: "2.72.0", sign_in: "gh auth login" },
};
const GITLAB: HostDeclaration = {
  key: "gitlab", name: "GitLab",
  operations: ["commit_checks"],
  access: { program: "glab", minimum_version: "1.78.0", sign_in: "glab auth login --hostname gitlab.com" },
};

const AT = 1_790_000_000_000;

function pr(number: number, over: Partial<PullRequest> = {}): PullRequest {
  return {
    number,
    title: `PR #${number}`,
    url: `https://github.com/acme/hide/pull/${number}`,
    badge: "open",
    review: null,
    is_draft: false,
    checks: "passing",
    state: "mergeable",
    head_branch: `feat/${number}`,
    base_branch: "main",
    updated_at_unix_ms: AT - number * 1000,
    work: {
      author: "operator",
      author_is_bot: false,
      mine: true,
      merge_state: "clean",
      review_requests: [],
      asked_of_me: "none",
      failed_checks: [],
      pending_checks: 0,
      queue: { state: "not_queued" },
      review_requested_at_unix_ms: null,
    },
    ...over,
  };
}

function project(id: string, pulls: PullRequest[], over: Partial<Workspace> = {}, githubOver: Record<string, unknown> = {}): Workspace {
  const checkout = {
    id: `${id}-main`,
    workspace_id: id,
    label: "main",
    branch: "main",
    path: `/${id}`,
    exists: true,
    is_primary: true,
    is_worktree: false,
    agent_scope: emptyScope(),
    github: {
      available: true,
      loading: false,
      stale: false,
      failure_category: null,
      last_success_at_unix_ms: AT - 60_000,
      host: GITHUB,
      repository: { name: `acme/${id}`, url: `https://github.com/acme/${id}` },
      ...githubOver,
    },
    tabs: [],
  } as unknown as Checkout;
  return {
    id,
    device_id: "local",
    label: id,
    path: `/${id}`,
    is_git: true,
    checkouts: [checkout],
    pull_requests: pulls,
    agent_scope: emptyScope(),
    ...over,
  } as unknown as Workspace;
}

const savedShell = useShellStore.getState();
const savedUi = useUiStore.getState();

afterEach(async () => {
  useShellStore.setState(savedShell, true);
  useUiStore.setState(savedUi, true);
  await clientI18n.changeLanguage("en");
  vi.unstubAllGlobals();
  document.body.innerHTML = "";
});

describe("overviewPrModel", () => {
  it("lists every open PR of the project including others' outside the personal board, and excludes merged/closed", () => {
    const agent = legacyAgentRow({ id: "p1", pane_id: "p1", identity_label: "Rex UI · 포커스 손보기", agent_kind: "claude", mark: "going", group: "working", status_code: "working" });
    const pulls = [
      pr(4171, { title: "Agent mergeable", state: "mergeable", work: { ...pr(4171).work!, mine: true } }),
      pr(4179, { title: "Agent CI running", state: "pending", checks: "pending", work: { ...pr(4179).work!, mine: true } }),
      pr(3589, { title: "External review ask", badge: "review", state: "pending", review: "review_required", work: { ...pr(3589).work!, author: "contributor", mine: false, asked_of_me: "direct" } }),
      // Another person's open PR not asked of me and not in agent_scope.prs.rows
      pr(3590, { title: "Teammate open PR", state: "pending", work: { ...pr(3590).work!, author: "teammate", mine: false, asked_of_me: "none" } }),
      pr(4152, { title: "Bot failed checks", state: "failed", checks: "failed", work: { ...pr(4152).work!, author: "dependabot", author_is_bot: true, mine: false } }),
      pr(4100, { title: "Already merged", badge: "merged", state: "merged" }),
      pr(4099, { title: "Already closed", badge: "closed", state: "closed" }),
    ];
    const ws = project("hide", pulls);
    ws.agent_scope = {
      ...emptyScope(),
      prs: {
        rows: [
          { number: 4171, group: "needs_you", fold: null, reason: { kind: "merge" }, agents: [{ pane_id: "p1", occurrence: 0 }], agent_pane: "p1", checkout_id: "hide-main", checkout_ids: ["hide-main"], issue: null },
          { number: 4179, group: "working", fold: null, reason: { kind: "ci", count: 1 }, agents: [], agent_pane: null, checkout_id: null, checkout_ids: [], issue: null },
          { number: 3589, group: "needs_you", fold: null, reason: { kind: "review", name: "contributor" }, agents: [], agent_pane: null, checkout_id: null, checkout_ids: [], issue: null },
          { number: 4152, group: "blocked", fold: null, reason: { kind: "failed", name: "ci" }, agents: [], agent_pane: null, checkout_id: null, checkout_ids: [], issue: null },
        ],
        groups: [
          { group: "needs_you", numbers: [4171, 3589] },
          { group: "working", numbers: [4179] },
          { group: "blocked", numbers: [4152] },
        ],
        needs_you: 2,
      },
    };
    const model = overviewPrModel([{ workspace: ws, agents: [agent], device: null }], AT);
    expect(model.counts).toEqual({ review: 2, agent: 2, other: 3, all: 5 });
    expect(overviewPrEntries(model, "all").map((entry) => entry.pr.number).sort()).toEqual([3589, 3590, 4152, 4171, 4179]);
    expect(overviewPrEntries(model, "review").map((entry) => entry.pr.number).sort()).toEqual([3589, 4171]);
    expect(overviewPrEntries(model, "agent").map((entry) => entry.pr.number).sort()).toEqual([4171, 4179]);
    expect(overviewPrEntries(model, "other").map((entry) => entry.pr.number).sort()).toEqual([3589, 3590, 4152]);
  });
});

describe("OverviewPrs", () => {
  async function mount(workspaces: Workspace[], agents: AgentRow[] = [], filter: OverviewPrFilter = "all") {
    vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
    await clientI18n.changeLanguage("ko");
    const rest = {
      navigator: { devices: [{ id: "local", kind: "local", label: "Local" }], workspaces },
      ui_state: { left_sidebar_visible: true },
    } as unknown as SnapshotRest;
    useShellStore.setState({ rest, agents, connection: "live" });
    useUiStore.getState().setOverview({ prFilter: filter });
    const events: { kind: string; payload: Record<string, unknown> }[] = [];
    const actions = createActions((event) => { events.push(event as { kind: string; payload: Record<string, unknown> }); return true; });
    const model = overviewPrModel(workspaces.map((workspace) => ({ workspace, agents, device: null })), AT);
    const container = document.createElement("div");
    document.body.append(container);
    const root = createRoot(container);
    await act(async () => root.render(
      <TooltipProvider>
        <OverviewPrs model={model} actions={actions} project={workspaces.length === 1 ? workspaces[0]! : null} showProject={workspaces.length > 1} />
      </TooltipProvider>,
    ));
    return {
      container,
      events,
      unmount: () => act(async () => root.unmount()),
    };
  }

  it("switches across the four chips, draws holder and state, and opens the PR card on press", async () => {
    const agent = legacyAgentRow({ id: "p1", pane_id: "p1", identity_label: "Rex UI · 포커스 손보기", agent_kind: "claude", mark: "going", group: "working", status_code: "working" });
    const ws = project("hide", [
      pr(4171, { title: "fix: pane focus depth", state: "mergeable", work: { ...pr(4171).work!, mine: true } }),
      pr(3589, { title: "feat: pin sessions", badge: "review", state: "pending", review: "review_required", work: { ...pr(3589).work!, author: "외부 기여자", mine: false, asked_of_me: "direct" } }),
      pr(4152, { title: "build: bump deps", state: "failed", checks: "failed", work: { ...pr(4152).work!, author: "dependabot", author_is_bot: true, mine: false } }),
    ]);
    ws.agent_scope = {
      ...emptyScope(),
      prs: {
        rows: [
          { number: 4171, group: "needs_you", fold: null, reason: { kind: "merge" }, agents: [{ pane_id: "p1", occurrence: 0 }], agent_pane: "p1", checkout_id: "hide-main", checkout_ids: ["hide-main"], issue: null },
          { number: 3589, group: "needs_you", fold: null, reason: { kind: "review", name: "외부 기여자" }, agents: [], agent_pane: null, checkout_id: null, checkout_ids: [], issue: null },
          { number: 4152, group: "blocked", fold: null, reason: { kind: "failed", name: "ci" }, agents: [], agent_pane: null, checkout_id: null, checkout_ids: [], issue: null },
        ],
        groups: [{ group: "needs_you", numbers: [4171, 3589] }, { group: "blocked", numbers: [4152] }],
        needs_you: 2,
      },
    };
    const { container, events, unmount } = await mount([ws], [agent]);
    try {
      const chips = [...container.querySelectorAll("[data-prs-filter]")].map((chip) => chip.getAttribute("data-prs-filter"));
      expect(chips).toEqual(["review", "agent", "other", "all"]);
      expect(container.querySelector('[data-prs-filter="review"]')?.textContent).toContain("리뷰 기다림");
      expect(container.querySelector('[data-prs-filter="agent"]')?.textContent).toContain("에이전트가 연 것");
      expect(container.querySelector('[data-prs-filter="other"]')?.textContent).toContain("다른 사람");
      expect(container.querySelector('[data-prs-filter="all"]')?.textContent).toBe("전체");

      // Holder and semantic state labels
      expect(container.querySelector('[data-pr="4171"] [data-pr-holder="agent"]')?.textContent).toContain("Rex UI · 포커스 손보기");
      expect(container.querySelector('[data-pr="4171"] [data-pr-state-label="mergeable"]')?.textContent).toBe("머지 가능");
      expect(container.querySelector('[data-pr="3589"] [data-pr-holder="author"]')?.textContent).toBe("외부 기여자");
      expect(container.querySelector('[data-pr="4152"] [data-pr-state-label="failed"]')?.textContent).toBe("검사 실패");
      expect(container.querySelector('[data-prs-host-link]')?.textContent).toContain("GitHub");

      // Switch to 다른 사람 chip
      await act(async () => container.querySelector<HTMLButtonElement>('[data-prs-filter="other"]')!.click());
      expect([...container.querySelectorAll("[data-pr]")].map((row) => row.getAttribute("data-pr"))).toEqual(["3589", "4152"]);

      // Switch to 에이전트가 연 것 chip and open the PR card
      await act(async () => container.querySelector<HTMLButtonElement>('[data-prs-filter="agent"]')!.click());
      expect([...container.querySelectorAll("[data-pr]")].map((row) => row.getAttribute("data-pr"))).toEqual(["4171"]);
      await act(async () => container.querySelector<HTMLButtonElement>('[data-pr-row="4171"]')!.click());
      expect(events.find((event) => event.kind === "pr_open")?.payload).toMatchObject({ workspace_id: "hide", pr_number: 4171 });

      // Clicking the agent holder focuses its pane without opening the PR card again
      const beforePrOpen = events.filter((event) => event.kind === "pr_open").length;
      await act(async () => container.querySelector<HTMLButtonElement>('[data-pr-agent="p1"]')!.click());
      expect(events.filter((event) => event.kind === "pr_open").length).toBe(beforePrOpen);
      expect(events.some((event) => event.kind === "focus_pane")).toBe(true);
    } finally {
      await unmount();
    }
  });

  it("shows the host-unreadable reason line when blocked or when one host fails beside another", async () => {
    const blockedWs = project("hide", [], {}, { available: false, failure_category: "not_logged_in", last_success_at_unix_ms: null });
    const blocked = await mount([blockedWs]);
    try {
      expect(blocked.container.querySelector('[data-prs-view="blocked"]')).not.toBeNull();
      expect(blocked.container.querySelector('[data-prs-open-settings="true"]')).not.toBeNull();
    } finally {
      await blocked.unmount();
    }

    const githubWs = project("web", [pr(41, { title: "GitHub PR" })]);
    const gitlabWs = project("api", [], {}, { available: false, failure_category: "not_logged_in", last_success_at_unix_ms: null, host: GITLAB, repository: { name: "gitlab.com/acme/api", url: "https://gitlab.com/acme/api" } });
    const mixed = await mount([githubWs, gitlabWs]);
    try {
      // GitHub PR stays listed while GitLab's unreadable reason line shows above it
      expect(mixed.container.querySelector('[data-pr="41"]')).not.toBeNull();
      const stale = mixed.container.querySelector('[data-prs-stale="true"]');
      expect(stale).not.toBeNull();
      expect(stale?.textContent).toContain("glab");
    } finally {
      await mixed.unmount();
    }
  });
});
