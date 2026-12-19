// Overview's PR list model (mission-170) and shared code-host reading state:
// joins each project's open `workspace.pull_requests` with the core's personal
// board rows (`agent_scope.prs.rows` from `hide-core/src/agent_state/work/board.rs`),
// keeping holders (`row.agents`), agent ownership (`row.by_agent`), review asks
// (`pr.work.asked_of_me`) and authorship (`pr.work.mine`, `author_is_bot`)
// strictly on core-owned facts while leaving unread answers uncounted.

import { scopeOccurrences, type PrBoard, type PrReason } from "./agentScope";
import { readsHere } from "./devices";
import { namedHost } from "./codeHost";
import { GH_REFUSAL_KEY, isGhRefusal, type GhRefusal } from "./githubFailure";
import { settled } from "./prMark";
import type { TFunction } from "i18next";
import type { AgentRow, Device, ExtraQuery, GithubStatus, PullRequest, Workspace } from "./snapshot";

/** One listed pull request: the core's row with everything it names. */
export type PrEntry = {
  /** `<project id>#<number>`: a number alone repeats across the projects Home gathers. */
  key: string;
  project: Workspace;
  /** The device's name when the project is on another machine. */
  device: string | null;
  pr: PullRequest;
  row: PrBoard["rows"][number];
  reason: PrReason;
  agents: AgentRow[];
};

/** How code host reads stand for the projects a list gathers (B39, B42, B43). */
export type PrReading = (
  /** The host's program could not be used at all: not installed, too old or not signed in. */
  | { state: "blocked"; category: GhRefusal }
  /** No project of the scope has been answered yet. */
  | { state: "reading" }
  /** The last read failed; the list keeps the last values, `minutes` old, and `unread` names the extra questions that were also unanswered. */
  | { state: "stale"; minutes: number | null; unread: ExtraQuery[] }
  /** The list was read and current, but the extra questions in `unread` were not answered, so what depends on them is unknown. */
  | { state: "partial"; unread: ExtraQuery[] }
  | { state: "ready" }
) & {
  /** Each host that is refused, failed or read in part, with its own reading and how it is named, so one host's success never hides another's failure. Absent when every host is ready or still reading its first answer. */
  hosts?: HostReading[];
};

/** One host's own reading, named as its declaration names it (`HostDeclaration`). */
export type HostReading = { key: string; name: string; program: string; reading: PrReading };

/** A status without a declaration is from a core before hosts, which read GitHub alone. */
const UNDECLARED: Omit<HostReading, "reading"> = namedHost(null);

export type PrScopeProject = { workspace: Workspace; agents: AgentRow[]; device: string | null };

/** A project is Git with a GitHub remote, so it has pull requests to list. */
export function hasPullRequests(workspace: Workspace): boolean {
  return workspace.is_git === true && !workspace.checkouts.some((checkout) => checkout.github?.failure_category === "no_github_remote");
}

function projectStatuses(workspace: Workspace): GithubStatus[] {
  return workspace.checkouts.flatMap((checkout) => (checkout.github ? [checkout.github] : []));
}

const EXTRA_QUERIES: readonly ExtraQuery[] = ["account", "review_requests", "merge_queue", "reviews"];

/**
 * The warning in the PRs tool while reading is not whole, or null when it
 * is: a failed read says how old the list is, and either state names the
 * extra questions that were not answered, in plain words, each host in its
 * own words; beside a host that answered, a refused host says so too. A
 * reading refused whole draws its own lines ([`blockedLines`]).
 */
export function readingWarning(reading: PrReading, t: TFunction<"translation">): string | null {
  if (reading.state === "blocked") return null;
  // A reading made without hosts is GitHub's, as before hosts.
  const lines = hostLines(reading.hosts ?? [{ ...UNDECLARED, reading }], t);
  return lines.length > 0 ? lines.join(" · ") : null;
}

/** The lines a reading refused before anything was read says: one per refused host. */
export function blockedLines(reading: PrReading & { state: "blocked" }, t: TFunction<"translation">): string[] {
  const refused = (reading.hosts ?? []).filter((host) => host.reading.state === "blocked");
  if (refused.length === 0) return [t(GH_REFUSAL_KEY[reading.category], { program: UNDECLARED.program })];
  return hostLines(refused, t);
}

/** Each listed host's line: a refusal names its program, a failed or partial read its host. */
export function hostLines(hosts: readonly HostReading[], t: TFunction<"translation">): string[] {
  return hosts.flatMap(({ name, program, reading }) => {
    if (reading.state === "blocked") return [t(GH_REFUSAL_KEY[reading.category], { program })];
    if (reading.state !== "stale" && reading.state !== "partial") return [];
    const names = reading.unread.map((query) => t(`work.lens.query.${query}`)).join(", ");
    if (reading.state === "partial") return [t("work.lens.partial", { host: name, names })];
    const age = reading.minutes === null ? t("work.lens.staleNow", { host: name }) : t("work.lens.stale", { host: name, minutes: reading.minutes });
    return [names ? `${age} · ${t("work.lens.unread", { names })}` : age];
  });
}

/**
 * Where GitHub reading stands over `projects`: a refusal of `gh` itself
 * speaks first, then a read that has not answered, then a failed read that
 * keeps its last values with their age.
 */
export function prReading(projects: readonly Workspace[], now: number): PrReading {
  return readingOfStatuses(projects.flatMap(projectStatuses), now);
}

/**
 * The same reading over the statuses a caller already holds, as the phone
 * gets them per project. Statuses are read per host, named by their
 * declaration (a status without one is GitHub's). The state is the reading
 * of the hosts that answered, as one host's was before hosts; `hosts` lists
 * every host refused, failed or read in part with its own reading, so one
 * host's success never hides another's refusal or first failure, in
 * whatever order the hosts come. A host still reading its first answer is
 * not listed: nothing can be done about it, and the list draws a reading
 * placeholder only while it is empty.
 */
export function readingOfStatuses(statuses: readonly GithubStatus[], now: number): PrReading {
  const byHost = new Map<string, { named: Omit<HostReading, "reading">; statuses: GithubStatus[] }>();
  for (const status of statuses) {
    const named = namedHost(status.host);
    const entry = byHost.get(named.key) ?? { named, statuses: [] };
    if (status.host) entry.named = named;
    entry.statuses.push(status);
    byHost.set(named.key, entry);
  }
  // Alone, a host keeps the reading one host had before hosts: a first
  // failure is still reading. Beside another, it is a failure of its own.
  const alone = byHost.size <= 1;
  const hosts: HostReading[] = [...byHost.values()]
    .sort((left, right) => left.named.key.localeCompare(right.named.key))
    .map(({ named, statuses: own }) => ({ ...named, reading: hostReadingOf(own, now, !alone) }));
  const listed = hosts.filter((host) => host.reading.state === "blocked" || host.reading.state === "stale" || host.reading.state === "partial");
  const withHosts = (reading: PrReading): PrReading => (listed.length > 0 ? { ...reading, hosts: listed } : reading);
  if (hosts.length === 0) return { state: "reading" };
  if (hosts.every((host) => host.reading.state === "blocked")) return withHosts(hosts[0]!.reading);
  const answered = new Set(hosts.filter((host) => host.reading.state !== "blocked" && host.reading.state !== "reading").map((host) => host.key));
  const own = statuses.filter((status) => answered.has(status.host?.key ?? UNDECLARED.key));
  return withHosts(answered.size > 0 ? hostReadingOf(own, now, false) : { state: "reading" });
}

/**
 * One host's reading. `firstFailure`: a failed read before any success
 * reads as failed with no age rather than as still reading, which is how a
 * host beside another that answered is told apart. A failed read is told by
 * its state, not by its optional category: an answer cut at the node's
 * byte cap carries none.
 */
function hostReadingOf(statuses: readonly GithubStatus[], now: number, firstFailure: boolean): PrReading {
  const answered = statuses.filter((status) => status.last_success_at_unix_ms != null);
  const refusal = statuses.map((status) => status.failure_category).find(isGhRefusal);
  if (refusal && answered.length === 0) return { state: "blocked", category: refusal };
  if (answered.length === 0) {
    const failed = statuses.some((status) => status.failure_category !== "no_github_remote" && (status.stale || status.failure_category != null));
    return firstFailure && failed ? { state: "stale", minutes: null, unread: [] } : { state: "reading" };
  }
  const failed = answered.some((status) => status.stale === true || (status.failure_category != null && !status.available));
  const unread = EXTRA_QUERIES.filter((query) => answered.some((status) => status.unread_queries?.includes(query)));
  if (failed) {
    const oldest = Math.min(...answered.map((status) => status.last_success_at_unix_ms!));
    return { state: "stale", minutes: Math.max(0, Math.floor((now - oldest) / 60_000)), unread };
  }
  return unread.length > 0 ? { state: "partial", unread } : { state: "ready" };
}

/** Whether the card can be opened for this project by this core; another machine's project goes to GitHub. */
export function opensCard(workspace: Workspace, devices: readonly Device[] | null | undefined): boolean {
  return readsHere(workspace, devices);
}

/** The entry of one pull request wherever the core placed it, for a card opened on a PR the list may not show. */
export function findPrEntry(scope: PrScopeProject, number: number): PrEntry | null {
  const { workspace, agents, device } = scope;
  if (!hasPullRequests(workspace)) return null;
  const row = workspace.agent_scope.prs.rows.find((candidate) => candidate.number === number);
  const pr = (workspace.pull_requests ?? []).find((candidate) => candidate.number === number);
  if (!row || !pr) return null;
  return {
    key: `${workspace.id}#${number}`,
    project: workspace,
    device,
    pr,
    row,
    reason: row.reason,
    agents: scopeOccurrences(row.agents, agents),
  };
}

/** The four filter chips of the Overview's PR part, in display order. */
export type OverviewPrFilter = "review" | "agent" | "other" | "all";
export const OVERVIEW_PR_FILTERS: readonly OverviewPrFilter[] = ["review", "agent", "other", "all"];

/** One open pull request listed in the Overview's PR part, including other people's open PRs. */
export type OverviewPrEntry = {
  key: string;
  project: Workspace;
  device: string | null;
  pr: PullRequest;
  /** The core board row when the core listed this PR; null for another person's PR outside the personal board. */
  row: PrBoard["rows"][number] | null;
  /** Live agents holding or working on this PR, as the core ordered `row.agents`. */
  agents: AgentRow[];
  /** True only when the core proved a review was asked of the operator or their team (`asked_of_me === "direct" | "team"`). */
  needsReview: boolean;
  /** True only when the core recorded an agent session or live agent on this PR (`row.by_agent` or `row.agents`). */
  byAgent: boolean;
  /** True only when not `byAgent` and the core proved another person or a bot opened it (`mine === false` or `author_is_bot`). Unread `mine == null` stays unknown (false for both `byAgent` and `byOther`). */
  byOther: boolean;
};

export type OverviewPrModel = {
  entries: OverviewPrEntry[];
  counts: Record<OverviewPrFilter, number>;
  reading: PrReading;
  /** Projects in scope that have a readable remote. */
  projects: number;
};

/**
 * Every open pull request of `projects`, others' included, narrowed by core
 * facts for the Overview's four chips (`리뷰 기다림`, `에이전트가 연 것`,
 * `다른 사람`, `전체`). Unread account or review-request answers remain
 * unknown: never counted into a decided chip, while `row.reason` carries the
 * core's `unjudged` line.
 */
export function overviewPrModel(projects: readonly PrScopeProject[], now: number): OverviewPrModel {
  const scoped = projects.filter((project) => hasPullRequests(project.workspace));
  const entries: OverviewPrEntry[] = [];
  for (const { workspace, agents, device } of scoped) {
    const board = workspace.agent_scope.prs;
    const byNumber = new Map(board.rows.map((row) => [row.number, row]));
    for (const pr of workspace.pull_requests ?? []) {
      if (pr.badge === "merged" || pr.badge === "closed" || settled(pr.state)) continue;
      const row = byNumber.get(pr.number) ?? null;
      const holders = row ? scopeOccurrences(row.agents, agents) : [];
      const byAgent = row?.by_agent === true || holders.length > 0;
      const byOther = !byAgent && (pr.work?.mine === false || pr.work?.author_is_bot === true);
      const needsReview = pr.work?.asked_of_me === "direct" || pr.work?.asked_of_me === "team";
      entries.push({ key: `${workspace.id}#${pr.number}`, project: workspace, device, pr, row, agents: holders, needsReview, byAgent, byOther });
    }
  }
  entries.sort((left, right) => {
    if (left.needsReview !== right.needsReview) return left.needsReview ? -1 : 1;
    const leftTurn = left.row?.group === "needs_you";
    const rightTurn = right.row?.group === "needs_you";
    if (leftTurn !== rightTurn) return leftTurn ? -1 : 1;
    const leftAt = left.pr.updated_at_unix_ms ?? -1;
    const rightAt = right.pr.updated_at_unix_ms ?? -1;
    if (leftAt !== rightAt) return rightAt - leftAt;
    return right.pr.number - left.pr.number;
  });
  const review = entries.filter((entry) => entry.needsReview).length;
  const agent = entries.filter((entry) => entry.byAgent).length;
  const other = entries.filter((entry) => entry.byOther).length;
  return {
    entries,
    counts: { review, agent, other, all: entries.length },
    reading: prReading(scoped.map((project) => project.workspace), now),
    projects: scoped.length,
  };
}

/** The entries matching one Overview PR filter chip. */
export function overviewPrEntries(model: OverviewPrModel, filter: OverviewPrFilter): OverviewPrEntry[] {
  switch (filter) {
    case "review":
      return model.entries.filter((entry) => entry.needsReview);
    case "agent":
      return model.entries.filter((entry) => entry.byAgent);
    case "other":
      return model.entries.filter((entry) => entry.byOther);
    case "all":
      return model.entries;
  }
}
