import type { TFunction } from "i18next";
import { pauseReasonText } from "./automationWords";
import { botThreadDot, rowBot, rowBotFace } from "./deskBots";
import { frontDeviceId } from "./devices";
import { deviceScope } from "./agentScope";
import { missionAskText } from "./missionList";
import { allAgents, elsewhereNeedsYou } from "./navigation";
import { askBotLine, ownAskKey, standOwnAsks, type OwnAsk } from "./ownAsks";
import { projectRows } from "./projects";
import { recentPanes, type PaletteVisit } from "./recent";
import { askHideEntry, BOTS_GROUP, COMMANDS_GROUP, FRONT_PROJECT_GROUP, NEEDS_YOU_GROUP, RECENT_GROUP, recentEntries, startAgentEntry, type SearchEntry, type SearchSection } from "./search";
import type { AgentRow, DeskJob, DeskSection, DeskThreadsSection, SnapshotRest } from "./snapshot";

const START_ROWS = 3;

export function paletteNeedsYou(rest: SnapshotRest | null, agents: AgentRow[], asks: OwnAsk[], entries: SearchEntry[], desk: DeskSection | null, threads: DeskThreadsSection | null, t: TFunction<"translation">): SearchEntry[] {
  const front = frontDeviceId(rest);
  const listed = allAgents(rest?.status?.remote, agents, rest?.navigator?.agent_scope, rest?.navigator?.devices);
  const elsewhere = elsewhereNeedsYou(rest, agents, front);
  const raised = projectRows([], {}, listed, deviceScope(rest, front), [], asks, elsewhere).filter((row) => row.kind === "raised").find((row) => row.group === "needs_you");
  const byPane = new Map(entries.flatMap((entry) => entry.paneId ? [[entry.paneId, entry] as const] : []));
  const byThread = new Map(entries.flatMap((entry) => entry.thread?.row ? [[entry.thread.number, entry.thread.row] as const] : []));
  const lines = standOwnAsks(raised?.agents ?? [], raised?.asks ?? [], front, (row) => row.deviceId ?? front, (row) => row.agent.state.request_since);
  const shown = lines.flatMap((line): SearchEntry[] => {
    if ("row" in line) {
      const entry = byPane.get(line.row.agent.pane_id);
      return entry ? [entry] : [];
    }
    const own = line.own;
    const base = { id: ownAskKey(own), group: NEEDS_YOU_GROUP };
    switch (own.kind) {
      case "desk": {
        const bot = rowBotFace(own.ask, desk);
        return [{
          ...base,
          kind: "thread",
          title: `#${own.ask.thread} ${own.ask.title}`,
          subtitle: askBotLine(own.ask, own.ask.bot ? bot : null, t),
          bot,
          botDot: botThreadDot(threads, rowBot(own.ask)),
          visitedAt: own.ask.since_unix_ms ?? undefined,
          thread: { number: own.ask.thread, bot: rowBot(own.ask), reply: true, row: byThread.get(own.ask.thread) },
        }];
      }
      case "mission":
        return [{ ...base, kind: "mission", title: own.ask.mission.title, subtitle: missionAskText(own.ask, t), missionId: own.ask.mission.id, deviceId: own.ask.mission.device_id }];
      case "automation":
        return [{ ...base, kind: "automation", title: own.ask.automation.name, subtitle: t("automationScreen.ask.line", { reason: pauseReasonText(own.ask.reason, t) }), automationId: own.ask.automation.id }];
      default:
        return [];
    }
  });
  return [...shown, ...entries.filter((entry) => entry.peer)].slice(0, START_ROWS);
}

function continueEntries(rest: SnapshotRest | null, entries: SearchEntry[], visits: readonly PaletteVisit[], needsYou: SearchEntry[], jobs: readonly DeskJob[]): SearchEntry[] {
  const savedBranches = recentEntries(rest);
  const byId = new Map([...savedBranches, ...entries].map((entry) => [entry.id, entry]));
  const threadByPane = new Map(jobs.flatMap((job) => job.pane_id && job.thread != null ? [[job.pane_id, job.thread] as const] : []));
  const seen = new Set(needsYou.map((entry) => entry.thread ? `thread:${entry.thread.number}` : entry.id));
  const usedVisits = new Set<string>();
  const shown: SearchEntry[] = [];
  const add = (entry: SearchEntry, visitedAt?: number) => {
    if (usedVisits.has(entry.id)) return;
    usedVisits.add(entry.id);
    const agent = entry.agent;
    const ownerThread = entry.paneId ? threadByPane.get(entry.paneId) : undefined;
    if (agent?.delegated || ownerThread !== undefined) {
      const ancestors = agent?.lineage_path_pane_ids ?? (agent?.lineage_parent_pane_id ? [agent.lineage_parent_pane_id] : []);
      const parent = ownerThread !== undefined ? byId.get(`thread:${ownerThread}`)
        : ancestors.map((pane) => byId.get(`agent:${pane}`)).find((one) => one?.agent && !one.agent.delegated);
      if (!parent) return;
      const folded = shown.find((one) => one.id === parent.id);
      if (folded) folded.foldedChildren = (folded.foldedChildren ?? 0) + 1;
      else if (shown.length < START_ROWS && !seen.has(parent.id)) {
        seen.add(parent.id);
        shown.push({ ...parent, foldedChildren: 1, visitedAt });
      }
      return;
    }
    if (seen.has(entry.id) || shown.length === START_ROWS || (entry.checkout && !entry.checkout.branch)) return;
    seen.add(entry.id);
    shown.push({ ...entry, visitedAt });
  };
  for (const visit of visits) {
    const entry = byId.get(visit.id);
    if (entry) add(entry, visit.at);
  }
  // Saved sections have their own ranks and carry no cross-kind visit time.
  for (const pane of recentPanes(rest)) {
    const entry = byId.get(`agent:${pane}`);
    if (entry) add(entry);
  }
  for (const checkout of savedBranches) add(checkout);
  return shown.map((entry) => entry.checkout ? { ...entry, title: entry.checkout.branch ?? entry.checkout.label, subtitle: entry.workspace?.label ?? "" } : entry);
}

function projectEntries(rest: SnapshotRest | null, device: string, project: string, entries: SearchEntry[], recent: SearchEntry[]): SearchEntry[] {
  const workspace = entries.find((entry) => entry.kind === "project" && entry.deviceId === device && entry.workspaceId === project)?.workspace;
  if (!workspace) return [];
  const missionBranches = new Set((rest?.missions?.items ?? [])
    .filter((mission) => mission.workspace_id === project && mission.device_id === device)
    .flatMap((mission) => mission.nodes.flatMap((node) => node.kind === "change" && node.branch ? [node.branch] : [])));
  const byPane = new Map(entries.flatMap((entry) => entry.agent ? [[entry.agent.pane_id, entry.agent] as const] : []));
  const managed = workspace.checkouts.filter((checkout) => {
    if (!checkout.is_worktree || checkout.is_primary) return false;
    if (checkout.branch && missionBranches.has(checkout.branch)) return true;
    const panes = checkout.tabs.flatMap((tab) => tab.panes);
    return panes.length > 0 && panes.every((pane) => {
      const agent = byPane.get(pane.id);
      return agent?.delegated === true && Boolean(agent.lineage_worktree_badge);
    });
  });
  const managedIds = new Set(managed.map((checkout) => checkout.id));
  const managedBranches = new Set(managed.flatMap((checkout) => checkout.branch ? [checkout.branch] : []));
  const continued = new Set(recent.map((entry) => entry.id));
  const inProject = entries.filter((entry) => entry.deviceId === device && entry.workspaceId === project);
  const pulls = inProject.filter((entry) => entry.pr && !(entry.pr.head_branch && managedBranches.has(entry.pr.head_branch)));
  const branches = inProject.flatMap((entry): SearchEntry[] => entry.checkout?.branch && !managedIds.has(entry.checkout.id) && !continued.has(entry.id)
    ? [{ ...entry, title: entry.checkout.branch, subtitle: "" }] : []);
  return [...pulls, ...branches];
}

export function emptySearchSections({ rest, entries, visits, needsYou, project, expanded, ask, jobs = [], t }: {
  rest: SnapshotRest | null;
  entries: SearchEntry[];
  visits: readonly PaletteVisit[];
  needsYou: SearchEntry[];
  project: { id: string; device: string } | null;
  expanded: boolean;
  ask: boolean;
  jobs?: readonly DeskJob[];
  t: TFunction<"translation">;
}): SearchSection[] {
  const recent = continueEntries(rest, entries, visits, needsYou, jobs);
  const work = project ? projectEntries(rest, project.device, project.id, entries, recent) : [];
  const projectName = entries.find((entry) => entry.kind === "project" && entry.deviceId === project?.device && entry.workspaceId === project?.id)?.workspace?.label;
  const more = work.length - START_ROWS;
  const first = work.slice(0, START_ROWS);
  const moreRow: SearchEntry = {
    id: "command:more-project",
    kind: "command",
    group: FRONT_PROJECT_GROUP,
    command: "more_project",
    title: expanded ? t("search.lessProject") : t("search.moreProject", { count: more }),
    subtitle: "",
  };
  return [
    { group: NEEDS_YOU_GROUP, entries: needsYou },
    { group: RECENT_GROUP, entries: recent },
    { group: BOTS_GROUP, entries: entries.filter((entry) => entry.kind === "bot") },
    { group: FRONT_PROJECT_GROUP, heading: projectName, entries: more > 0 ? [...first, moreRow, ...(expanded ? work.slice(START_ROWS) : [])] : first },
    { group: COMMANDS_GROUP, entries: [startAgentEntry(t, true), ...(ask ? [askHideEntry("", t)] : [])] },
  ].filter((section) => section.entries.length > 0);
}
