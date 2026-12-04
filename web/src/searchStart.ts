import type { TFunction } from "i18next";
import { pauseReasonText } from "./automationWords";
import { rowBot, rowBotFace } from "./deskBots";
import { frontDeviceId } from "./devices";
import { deviceScope } from "./agentScope";
import { missionAskText } from "./missionList";
import { allAgents, elsewhereNeedsYou } from "./navigation";
import { askBotLine, ownAskKey, standOwnAsks, type OwnAsk } from "./ownAsks";
import { projectRows } from "./projects";
import { recentPanes, type PaletteVisit } from "./recent";
import { BOTS_GROUP, COMMANDS_GROUP, FRONT_PROJECT_GROUP, NEEDS_YOU_GROUP, RECENT_GROUP, recentEntries, startAgentEntry, type SearchEntry, type SearchSection } from "./search";
import type { AgentRow, DeskJob, DeskSection, SnapshotRest } from "./snapshot";

const START_ROWS = 3;

export function paletteNeedsYou(rest: SnapshotRest | null, agents: AgentRow[], asks: OwnAsk[], entries: SearchEntry[], desk: DeskSection | null, t: TFunction<"translation">): SearchEntry[] {
  const front = frontDeviceId(rest);
  const listed = allAgents(rest?.status?.remote, agents, rest?.navigator?.agent_scope, rest?.navigator?.devices);
  const elsewhere = elsewhereNeedsYou(rest, agents, front);
  const raised = projectRows([], {}, listed, deviceScope(rest, front), [], asks, elsewhere).filter((row) => row.kind === "raised").find((row) => row.group === "needs_you");
  const byPane = new Map(entries.flatMap((entry) => entry.paneId ? [[entry.paneId, entry] as const] : []));
  const byThread = new Map(entries.flatMap((entry) => entry.thread ? [[entry.thread.number, entry] as const] : []));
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
        const thread = byThread.get(own.ask.thread);
        const bot = thread?.bot ?? rowBotFace(own.ask, desk);
        return [{
          ...base,
          kind: "thread",
          title: `#${own.ask.thread} ${own.ask.title}`,
          subtitle: askBotLine(own.ask, own.ask.bot ? bot : null, t),
          bot,
          botDot: thread?.botDot,
          visitedAt: own.ask.since_unix_ms ?? undefined,
          thread: { number: own.ask.thread, bot: rowBot(own.ask), reply: true, row: thread?.thread?.row },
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

function continueEntries(rest: SnapshotRest | null, entries: SearchEntry[], savedBranches: SearchEntry[], visits: readonly PaletteVisit[], needsYou: SearchEntry[], jobs: readonly DeskJob[]): SearchEntry[] {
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
  return shown.map((entry) => {
    if (entry.checkout) return { ...entry, title: entry.checkout.branch ?? entry.checkout.label, subtitle: entry.workspace?.label ?? "" };
    if (entry.agent) return { ...entry, subtitle: entry.place ?? "" };
    return entry;
  });
}

function projectEntries(device: string, project: string, entries: SearchEntry[], recent: SearchEntry[]): SearchEntry[] {
  const continued = new Set(recent.map((entry) => entry.id));
  const inProject = entries.filter((entry) => entry.deviceId === device && entry.workspaceId === project);
  const pulls = inProject.filter((entry) => entry.pr);
  const branches = inProject.flatMap((entry): SearchEntry[] => entry.checkout?.branch && !continued.has(entry.id)
    ? [{ ...entry, title: entry.checkout.branch, subtitle: "" }] : []);
  return [...pulls, ...branches];
}

/** A mission's own change node assigns its branch in this project on this device. A lineage badge only names where a child ran. */
function visibleWork(rest: SnapshotRest | null, entries: SearchEntry[]) {
  const branchKey = (device: string | undefined, project: string | undefined, branch: string) => JSON.stringify([device, project, branch]);
  const missionBranches = new Set<string>();
  for (const mission of rest?.missions?.items ?? []) {
    for (const node of mission.nodes) {
      if (node.kind === "change" && node.branch && !node.outside) missionBranches.add(branchKey(mission.device_id, mission.workspace_id, node.branch));
    }
  }
  const managedBranches = new Set<string>();
  const managedCheckouts = new Set<string>();
  const checkoutKey = (entry: SearchEntry) => JSON.stringify([entry.deviceId, entry.checkoutId]);
  for (const entry of entries) {
    const checkout = entry.checkout;
    if (!checkout?.is_worktree || checkout.is_primary || !checkout.branch) continue;
    const key = branchKey(entry.deviceId, entry.workspaceId, checkout.branch);
    if (!missionBranches.has(key)) continue;
    managedBranches.add(key);
    managedCheckouts.add(checkoutKey(entry));
  }
  const eligible = (entry: SearchEntry) => {
    if (entry.kind === "checkout") return !managedCheckouts.has(checkoutKey(entry));
    const head = entry.pr?.head_branch;
    return !head || !managedBranches.has(branchKey(entry.deviceId, entry.workspaceId, head));
  };
  return { entries: entries.filter(eligible), savedBranches: recentEntries(rest).filter(eligible) };
}

export function emptySearchSections({ rest, entries, visits, needsYou, project, expanded, jobs = [], t }: {
  rest: SnapshotRest | null;
  entries: SearchEntry[];
  visits: readonly PaletteVisit[];
  needsYou: SearchEntry[];
  project: { id: string; device: string } | null;
  expanded: boolean;
  jobs?: readonly DeskJob[];
  t: TFunction<"translation">;
}): SearchSection[] {
  const visible = visibleWork(rest, entries);
  const recent = continueEntries(rest, visible.entries, visible.savedBranches, visits, needsYou, jobs);
  const work = project ? projectEntries(project.device, project.id, visible.entries, recent) : [];
  const pulls = work.filter((entry) => entry.pr).length;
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
    { group: RECENT_GROUP, caption: t("search.recentOrder"), entries: recent },
    { group: BOTS_GROUP, entries: entries.filter((entry) => entry.kind === "bot") },
    { group: FRONT_PROJECT_GROUP, heading: projectName, caption: t("search.projectCounts", { branches: work.length - pulls, pulls }), entries: more > 0 ? [...first, moreRow, ...(expanded ? work.slice(START_ROWS) : [])] : first },
    { group: COMMANDS_GROUP, entries: [startAgentEntry(t, true)] },
  ].filter((section) => section.entries.length > 0);
}
