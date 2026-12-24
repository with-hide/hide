import type { TFunction } from "i18next";
import { pauseReasonText } from "./automationWords";
import { rowBot, rowBotFace } from "./deskBots";
import { deviceBotFace } from "./deviceBots";
import { frontDeviceId } from "./devices";
import { deviceScope } from "./agentScope";
import { missionAskText } from "./missionList";
import { allAgents, elsewhereNeedsYou } from "./navigation";
import { askBotLine, ownAskKey, standOwnAsks, type OwnAsk } from "./ownAsks";
import { projectRows } from "./projects";
import { remoteContext, remoteView } from "./remote";
import { BOTS_GROUP, COMMANDS_GROUP, FRONT_PROJECT_GROUP, NEEDS_YOU_GROUP, RECENT_GROUP, conversationEntry, foldSection, startAgentEntry, type SearchEntry, type SearchSection } from "./search";
import type { AgentRow, DeskJob, DeskSection, DeskThreadsSection, SnapshotRest } from "./snapshot";
import type { useUiStore } from "./ui";

const START_ROWS = 3;
/** 이어서 holds the last conversations a person still has in mind (operator 2026-12-22). */
const CONTINUE_ROWS = 5;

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
        const bot = own.ask.device_bot ? deviceBotFace(own.ask.device_bot) : thread?.bot ?? rowBotFace(own.ask, desk);
        return [{
          ...base,
          kind: "thread",
          title: `#${own.ask.thread} ${own.ask.title}`,
          subtitle: askBotLine(own.ask, own.ask.bot ? bot : null, t),
          bot,
          botDot: thread?.botDot,
          at: own.ask.since_unix_ms ?? undefined,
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

/** The conversations the operator is looking at as ⌘K opens, by entry id: 이어서 goes on with another one. None under a layer that covers them. */
export function conversationsInFront(rest: SnapshotRest | null, ui: Pick<ReturnType<typeof useUiStore.getState>, "screen" | "overviewOpen" | "searchOver" | "deskRoom">, threads: DeskThreadsSection | null): string[] {
  if (ui.overviewOpen || ui.searchOver === "settings") return [];
  if (ui.screen?.kind === "desk") {
    const { left, thread, bot } = ui.deskRoom;
    const talk = thread ?? threads?.bots?.find((one) => one.bot === bot)?.conversation?.number;
    return [...(left?.session ? [`agent:${left.session.pane}`] : []), ...(talk === undefined ? [] : [`thread:${talk}`])];
  }
  if (ui.screen?.kind !== "workspace") return [];
  const remote = remoteContext(rest);
  const pane = remote ? remoteView(remote.session, rest?.workspace_view)?.focusedPaneId : rest?.focused?.pane_id;
  return pane ? [`agent:${pane}`] : [];
}

/**
 * The sessions, bot threads and bots' own conversations the operator last asked something of themselves, newest first
 * (operator 2026-12-22). What another agent or an automation sent moves none of them, and one only looked at is ⌃Tab's.
 * `taken` are the ones standing above and the ones in front.
 */
function continueEntries(entries: SearchEntry[], taken: Iterable<string>, jobs: readonly DeskJob[], t: TFunction<"translation">): SearchEntry[] {
  const talks = entries.flatMap((entry) => entry.conversation ? [conversationEntry(entry, entry.conversation, t)] : []);
  const all = [...entries, ...talks];
  const byId = new Map(all.map((entry) => [entry.id, entry]));
  const threadByPane = new Map(jobs.flatMap((job) => job.pane_id && job.thread != null ? [[job.pane_id, job.thread] as const] : []));
  const seen = new Set(taken);
  const shown: SearchEntry[] = [];
  const asked = all.filter((entry) => entry.askedAt !== undefined).sort((left, right) => right.askedAt! - left.askedAt!);
  for (const entry of asked) {
    const agent = entry.agent;
    const ownerThread = entry.paneId ? threadByPane.get(entry.paneId) : undefined;
    const child = agent?.delegated || ownerThread !== undefined;
    const ancestors = agent?.lineage_path_pane_ids ?? (agent?.lineage_parent_pane_id ? [agent.lineage_parent_pane_id] : []);
    // A delegated session or a bot thread's stands under what started it, as the lists fold it.
    const row = !child ? entry
      : ownerThread !== undefined ? byId.get(`thread:${ownerThread}`)
        : ancestors.map((pane) => byId.get(`agent:${pane}`)).find((one) => one?.agent && !one.agent.delegated);
    if (!row) continue;
    const listed = shown.find((one) => one.id === row.id);
    if (listed) {
      if (child) listed.foldedChildren = (listed.foldedChildren ?? 0) + 1;
      continue;
    }
    if (seen.has(row.id) || shown.length === CONTINUE_ROWS) continue;
    seen.add(row.id);
    // The row's own state stands at its end, so its bot's tile dot, which speaks for all the bot's threads, does not.
    shown.push({ ...row, at: entry.askedAt, botDot: undefined, ...(row.agent ? { subtitle: row.place ?? "" } : {}), ...(child ? { foldedChildren: 1 } : {}) });
  }
  return shown;
}

function projectEntries(device: string, project: string, entries: SearchEntry[]): SearchEntry[] {
  const inProject = entries.filter((entry) => entry.deviceId === device && entry.workspaceId === project);
  const pulls = inProject.filter((entry) => entry.pr);
  const branches = inProject.flatMap((entry): SearchEntry[] => entry.checkout?.branch
    ? [{ ...entry, title: entry.checkout.branch, subtitle: "" }] : []);
  return [...pulls, ...branches];
}

/** A mission's own change node assigns its branch in this project on this device. A lineage badge only names where a child ran. */
function visibleWork(rest: SnapshotRest | null, entries: SearchEntry[]): SearchEntry[] {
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
  return entries.filter(eligible);
}

export function emptySearchSections({ rest, entries, front, needsYou, project, expanded, jobs = [], t }: {
  rest: SnapshotRest | null;
  entries: SearchEntry[];
  /** The conversations in front (`conversationsInFront`). */
  front: readonly string[];
  needsYou: SearchEntry[];
  project: { id: string; device: string } | null;
  expanded: boolean;
  jobs?: readonly DeskJob[];
  t: TFunction<"translation">;
}): SearchSection[] {
  const above = needsYou.map((entry) => entry.thread ? `thread:${entry.thread.number}` : entry.id);
  const recent = continueEntries(entries, [...above, ...front], jobs, t);
  const work = project ? projectEntries(project.device, project.id, visibleWork(rest, entries)) : [];
  const pulls = work.filter((entry) => entry.pr).length;
  const projectName = entries.find((entry) => entry.kind === "project" && entry.deviceId === project?.device && entry.workspaceId === project?.id)?.workspace?.label;
  const projectGroup = foldSection({ group: FRONT_PROJECT_GROUP, heading: projectName, caption: t("search.projectCounts", { branches: work.length - pulls, pulls }), entries: work }, START_ROWS, expanded, t);
  return [
    { group: NEEDS_YOU_GROUP, entries: needsYou },
    { group: RECENT_GROUP, caption: t("search.recentOrder"), entries: recent },
    { group: BOTS_GROUP, entries: entries.filter((entry) => entry.kind === "bot") },
    projectGroup,
    { group: COMMANDS_GROUP, entries: [startAgentEntry(t, true)] },
  ].filter((section) => section.entries.length > 0);
}
