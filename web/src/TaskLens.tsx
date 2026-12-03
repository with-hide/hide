import { AgentRecordTitle } from "./components/agent-record-title";
import { botStarter } from "./bots";
import { ChevronDownIcon, ChevronRightIcon, EllipsisIcon, FileTextIcon, GitBranchIcon, PlusIcon, ServerIcon, StarIcon } from "lucide-react";
import { useBesideDesk } from "./components/sidebar-agent-row";
import { Fragment, memo, useContext, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type KeyboardEvent, type ReactNode } from "react";
import type { TFunction } from "i18next";
import type { Actions } from "./actions";
import { deviceScope } from "./agentScope";
import { AgentRowMark } from "./AgentRowMark";
import { useAgentLogosShown } from "./agentLogoMode";
import { agentProductName } from "./agentAdapters";
import { agentWithProfile, leftTail, asksBehindTail, recordWords, forkLabel, leadWord, lineParts, markTone, markWords, rowDimmed, rowLine, rowSentence, stateLine, turnWorks, withoutLook, type LineParts } from "./agentRow";
import { AgentForkMark } from "./components/fork-mark";
import { RevisitStar, starred } from "./components/revisit-mark";
import { AskLine, askParts, DecisionViewsCount, TreeChevron, TreeRails, type TreePlace } from "./components/agent-tree";
import { SubagentTreeRow } from "./components/subagent-row";
import { HumanTurnDone, HumanTurnLine } from "./components/human-turn";
import { childrenOf } from "./components/agent-tree-popover";
import { Elapsed } from "./components/elapsed";
import { AgentPrMark } from "./components/pr-mark";
import { MissionChip } from "./components/mission-chip";
import { SidebarMissionRow, useEveryDeviceMissionAsks, useMissionAsks } from "./components/sidebar-mission-row";
import { LookChip } from "./components/linked-view";
import { SidebarAutomationLookRow, SidebarAutomationRow, useEveryDeviceAutomationAsks, useEveryDeviceAutomationLooks } from "./components/sidebar-automation-row";
import { automationOwnAsks, automationRests, deskOwnAsks, missionOwnAsks, ownAskKey, type OwnAsk } from "./ownAsks";
import { SidebarDeskAskRow, useEveryDeviceDeskAsks } from "./components/sidebar-desk-ask-row";
import { DeviceChip } from "./components/device-chip";
import { RowLineText } from "./components/row-line-text";
import { StatusMark } from "./components/status-mark";
import { Button } from "./components/ui/button";
import { RowButton } from "./components/ui/row-button";
import { Keycap } from "./components/ui/keycap";
import { ToggleGroup, ToggleGroupItem } from "./components/ui/toggle-group";
import { EntryContextMenu, EntryDropdown, type MenuEntry } from "./components/entry-menu";
import { PartsMark } from "./components/pr-mark";
import { archivedProject, archivedRows, archiveOffer } from "./archive";
import { SidebarProjectFilter, ToolProjectFilter, useSidebarProject } from "./SidebarProjectFilter";
import { prMarkParts } from "./prMark";
import { Hint } from "./components/ui/tooltip";
import { deviceConnected, frontDeviceId } from "./devices";
import { automationBadge, automationNames, automationRun, hideAiWords, homeTurnLine, taskLine } from "./hideAiOrigin";
import { useInterfaceTranslation } from "./i18n/client";
import { cn } from "./lib/utils";
import { numberedPanes, numberOf } from "./numbering";
import { allAgents as everyPaneAgent, agentsByPane } from "./paneAgents";
import { rowPulls } from "./prMark";
import { machineName } from "./screenMachine";
import { checkoutPathOfPane, sessionTreeLines } from "./sessionTree";
import { sessionOfAgent } from "./sessionWork";
import { commandLabel } from "./shortcutLabels";
import { revealRow, sidebarFocusPane } from "./sidebarFocus";
import { siblingsShown, type SidebarTreeLine } from "./sidebarTree";
import { catalogWorkspaces, listedCatalog, localDeviceId, SIDEBAR_LENSES, type AgentRow, type TaskView } from "./snapshot";
import { useShellStore } from "./store";
import { drawnTasks, elsewhereTasks, restingRows, restingSince, rowCount, TASK_GROUPS, taskFoldKey, taskList, taskSections, type ArchivedEntry, type BandRow, type TaskEntry, type TaskGroup, type TaskGroupState } from "./taskList";
import { useUiStore } from "./ui";
import { InToolCell, ToolLabel } from "./components/tool-mark";
import type { TaskState, ToolCell } from "./agentScope";
import { toolProjectChoice, toolTaskList } from "./toolCells";
import { PeerWorkRows, usePeerRows } from "./GuestWorkRows";
import { ListMotion, motionKey } from "./components/list-motion";

const NO_FOLDS: string[] = [];
const NO_PANES: ReadonlySet<string> = new Set();
/** A mission row's mark stands on a task row's mark column, past the chevron's lane. */
const MISSION_INSET = "calc(var(--size-lineage-chevron) + var(--spacing-xs))";

/** The names a task row and an item row slide under (`ListMotion`), the same wherever the row is drawn and in the fold that holds it. */
const taskMotion = (entry: TaskEntry) => motionKey("task", entry.agent.pane_id);
const askMotion = (own: OwnAsk) => motionKey("ask", ownAskKey(own));
/** A row's second line by the task's state: a question and a block are the operator's turn, both in the warning colour (B8; status-marks B32). */
const LINE_TONE: Partial<Record<TaskState, string>> = { needs_you: "text-warning", blocked: "text-warning" };

/** A group's name: in a tool's cell 내 차례 is the tool's turn to answer and 읽을 것 is what it finished. */
function groupLabel(state: TaskGroupState, tool: boolean, t: TFunction<"translation">): string {
  return tool && (state === "needs_you" || state === "done") ? t(`taskLens.tool.group.${state}`) : t(`taskLens.group.${state}`);
}

/**
 * The sidebar's 프로젝트 | 태스크 | PR switch (PRD sidebar-task-lens B1, B39):
 * under the head, right above the list, a device's cell's and a tool's
 * alike, with one stored choice. ⇧⌘B turns it.
 */
export function SidebarLensSwitch({ actions }: { actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const lens = useShellStore((s) => s.rest?.ui_state?.sidebar_lens ?? "projects");
  const chord = useShellStore((s) => commandLabel("toggle_sidebar_lens", s.rest?.ui_state));
  return (
    <div className="shrink-0 px-sm pt-xs pb-xxs">
      <Hint label={t("taskLens.switch")} shortcut={chord || null}>
        <ToggleGroup type="single" value={lens} onValueChange={(id) => { const next = SIDEBAR_LENSES.find((l) => l === id); if (next && next !== lens) actions.setSidebarLens(next); }} aria-label={t("taskLens.switch")} className="flex w-full min-w-0" data-sidebar-lens={lens}>
          {SIDEBAR_LENSES.map((id) => (
            <ToggleGroupItem key={id} value={id} data-sidebar-lens-option={id} className="min-w-0 flex-1 text-caption">
              <span className="truncate">{t(`taskLens.lens.${id}`)}</span>
            </ToggleGroupItem>
          ))}
        </ToggleGroup>
      </Hint>
    </div>
  );
}

/**
 * The 태스크 list (B4-B22): every task of the rail's device, grouped by state
 * or by project. A row stands for a task's root agent; its descendants open
 * under it. The row of the pane with the keyboard is selected, as in the
 * 프로젝트 tree.
 */
export function TaskLens({ actions }: { actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const rest = useShellStore((s) => s.rest);
  const localAgents = useShellStore((s) => s.agents);
  const deviceId = frontDeviceId(rest);
  // The project chip, or a 현황 tile, narrows the list to a project, read from that project's own scope (PRD lane-two-columns B27).
  const filter = useSidebarProject(deviceId);
  const scope = filter ? (catalogWorkspaces(rest).find((row) => row.id === filter.workspace_id && row.device_id === deviceId)?.agent_scope ?? null) : deviceScope(rest, deviceId);
  const view: TaskView = rest?.ui_state?.task_view ?? "status";
  const folds = rest?.ui_state?.sessions_expanded_agent_pane_ids ?? NO_FOLDS;
  const connected = deviceConnected(rest, deviceId);
  const inWorkspace = useUiStore((s) => s.screen?.kind === "workspace" && !s.overviewOpen);
  const focusedPane = useShellStore((s) => s.focusedPaneId);
  // Lineage crosses devices, so a row's children are read from every device's agents.
  const agents = useMemo(() => everyPaneAgent(localAgents, rest?.status?.remote), [localAgents, rest?.status?.remote]);
  const byPane = useMemo(() => agentsByPane(agents), [agents]);
  // A run in an automation's own folder stands under no project (PRD automations B30).
  const projects = useMemo(() => listedCatalog(rest), [rest]);
  const archived = useMemo(() => {
    const rows = archivedRows(rest, deviceId);
    return filter ? rows.filter((row) => archivedProject(row, catalogWorkspaces(rest))?.id === filter.workspace_id) : rows;
  }, [rest, deviceId, filter]);
  // A mission that is its own Needs You item stands in 내 차례 as it does in the 프로젝트 list, counted with the tasks.
  // 내 차례 lists every connected device's tasks and missions, each other device's named on its row, unless a project narrows the list.
  const ownAsks = useMissionAsks(deviceId, filter?.workspace_id ?? null);
  const everyAsk = useEveryDeviceMissionAsks(deviceId);
  // An automation stopped for a person stands in 내 차례 beside them (PRD automations B23); it is no project's, so a project filter leaves it out.
  // A once automation whose run ended stands there after them (mission-104 S-4).
  const everyAutomation = useEveryDeviceAutomationAsks(deviceId);
  const everyLook = useEveryDeviceAutomationLooks(deviceId);
  // A Hide Bot thread that asks stands there too (PRD hide-bot-threads D-29, B54); it is no project's either.
  const everyDesk = useEveryDeviceDeskAsks(deviceId);
  const asks = useMemo(() => (filter ? missionOwnAsks(ownAsks) : [...missionOwnAsks(everyAsk), ...automationOwnAsks(everyAutomation, everyLook), ...deskOwnAsks(everyDesk)]), [filter, ownAsks, everyAsk, everyAutomation, everyLook, everyDesk]);
  // An automation's run looked at after it came to 내 차례 rests in 쉬는 중 on the machine that runs it, whose core keeps
  // the automations this window reads; it is no project's, so a project filter leaves it out.
  const section = useShellStore((s) => s.automations);
  const local = deviceId === localDeviceId(rest);
  const rests = useMemo(() => (filter || !local ? [] : automationRests(section, deviceId)), [filter, local, section, deviceId]);
  const elsewhere = useMemo(() => (filter ? [] : elsewhereTasks(rest?.navigator?.devices, deviceId, (id) => deviceConnected(rest, id), (id) => machineName(rest?.navigator?.devices, id, t))), [filter, rest, deviceId, t]);
  const list = useMemo(() => taskList(scope?.tasks, deviceId, byPane, projects, view, archived, asks, elsewhere, rests), [scope?.tasks, deviceId, byPane, projects, view, archived, asks, elsewhere, rests]);
  // A connected machine's own rows are listed with this computer's, so a list with nothing of its own, or a computer with no project yet, still draws them (PRD device-connect-iroh B49).
  // The work another machine started here is not: it is that machine's, in its own list, and stands only in the 프로젝트 tab (B10).
  const otherMachines = useShellStore((s) => (s.rest?.navigator?.peer_work ?? []).some((peer) => (peer.rows?.length ?? 0) > 0));
  const noProject = rest !== null && projects.every((project) => project.device_id !== deviceId);
  const unresponsive = rest !== null && !connected ? (rest.navigator?.devices?.find((device) => device.id === deviceId) ? machineName(rest.navigator?.devices, deviceId, t) : deviceId) : null;
  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col" data-task-lens={view}>
      <div className="flex shrink-0 items-center gap-xs px-md py-xs text-micro text-muted-foreground">
        <SidebarProjectFilter deviceId={deviceId} actions={actions} />
        <span className="min-w-0 flex-1 truncate" data-task-count={scope ? list.total : undefined}>{scope ? t("taskLens.count", { count: list.total }) : t("taskLens.countLoading")}</span>
        <ViewSwitch view={view} actions={actions} />
      </div>
      {unresponsive ? (
        <p role="status" className="flex shrink-0 items-center gap-xs px-md pb-xs text-micro text-muted-foreground" data-task-unresponsive={deviceId}>
          <ServerIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" />
          <span className="min-w-0 truncate">{t("taskLens.unresponsive", { device: unresponsive })}</span>
        </p>
      ) : null}
      {rest === null || !scope ? <TaskSkeleton /> : noProject && !otherMachines ? <NoProject actions={actions} /> : list.total === 0 && list.groups.length === 0 && list.resting.length === 0 && list.rests.length === 0 && list.cleanup.length === 0 && list.archived.length === 0 && !otherMachines ? <NoTasks actions={actions} /> : (
        <TaskGroups list={list} view={view} showProject={view === "status" && !filter} byPane={byPane} agents={agents} folds={folds} focusedPane={inWorkspace ? focusedPane : null} disabled={!connected} actions={actions} />
      )}
    </div>
  );
}

/**
 * A tool's cell's 태스크 list (PRD hide-external-control B40, B42, B45;
 * operator decision 2026-11-15): the work the tool keeps, by state or by
 * project under the same `상태 | 프로젝트` switch and stored choice as the
 * operator's list, the state view's first group what waits on the tool's
 * answer, then 작업 중 and 끝남. The project chip narrows it on the same
 * stored choice, read for the tool (`ToolProjectFilter`). A task on another
 * device names it on its row; a cell with no work says so. The operator
 * answers in a row's pane from here as anywhere (B43).
 */
export function ToolTaskLens({ tool, actions }: { tool: ToolCell; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const rest = useShellStore((s) => s.rest);
  const localAgents = useShellStore((s) => s.agents);
  const view: TaskView = rest?.ui_state?.task_view ?? "status";
  const folds = rest?.ui_state?.sessions_expanded_agent_pane_ids ?? NO_FOLDS;
  const inWorkspace = useUiStore((s) => s.screen?.kind === "workspace" && !s.overviewOpen);
  const focusedPane = useShellStore((s) => s.focusedPaneId);
  const agents = useMemo(() => everyPaneAgent(localAgents, rest?.status?.remote), [localAgents, rest?.status?.remote]);
  const byPane = useMemo(() => agentsByPane(agents), [agents]);
  const chosen = toolProjectChoice(rest, tool);
  const list = useMemo(() => toolTaskList(rest, tool, byPane, (id) => machineName(rest?.navigator?.devices, id, t), view, chosen), [rest, tool, byPane, t, view, chosen]);
  // A project group holds its own resting and cleanup rows; the state view holds them under every group.
  const count = list.groups.reduce((sum, group) => sum + rowCount(group.bands) + group.resting.length + group.cleanup.length, 0) + list.resting.length + list.cleanup.length;
  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col" data-task-lens={view} data-tool-cell={tool.connection}>
      <div className="flex shrink-0 items-center gap-xs px-md py-xs text-micro text-muted-foreground">
        <ToolProjectFilter tool={tool} chosen={chosen} actions={actions} />
        <span className="min-w-0 flex-1 truncate" data-task-count={count}>{t("taskLens.count", { count })}</span>
        <ViewSwitch view={view} actions={actions} />
      </div>
      {count === 0 ? (
        <NoTasks actions={actions} tool />
      ) : (
        <InToolCell.Provider value={true}>
          <TaskGroups list={list} view={view} showProject={view === "status" && !chosen} byPane={byPane} agents={agents} folds={folds} focusedPane={inWorkspace ? focusedPane : null} disabled={false} actions={actions} />
        </InToolCell.Provider>
      )}
    </div>
  );
}

const TASK_VIEWS: readonly TaskView[] = ["status", "project"];

function ViewSwitch({ view, actions }: { view: TaskView; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  return (
    <ToggleGroup type="single" value={view} onValueChange={(id) => { const next = TASK_VIEWS.find((v) => v === id); if (next && next !== view) actions.setTaskView(next); }} aria-label={t("taskLens.view")} className="shrink-0" data-task-view={view}>
      {TASK_VIEWS.map((id) => (
        <ToggleGroupItem key={id} value={id} size="xs" data-task-view-option={id}>
          {t(`taskLens.view.${id}`)}
        </ToggleGroupItem>
      ))}
    </ToggleGroup>
  );
}

/** The first read (B20): a few quiet bars, no number. */
function TaskSkeleton() {
  const { t } = useInterfaceTranslation();
  return (
    <div role="status" aria-label={t("taskLens.loading")} className="flex flex-col gap-md px-md py-sm" data-task-loading="true">
      {[0, 1, 2, 3].map((key) => (
        <span key={key} className="flex flex-col gap-xs">
          <span className="h-xs w-3/4 rounded-full bg-muted" />
          <span className="h-xs w-1/2 rounded-full bg-muted" />
        </span>
      ))}
    </div>
  );
}

/**
 * An empty 태스크 list: a device's offers a new agent; a tool's says in its
 * words that the tool keeps nothing (B42), since what the operator starts is
 * never the tool's work.
 */
function NoTasks({ actions, tool = false }: { actions: Actions; tool?: boolean }) {
  const { t } = useInterfaceTranslation();
  return (
    <div className="flex flex-col items-start gap-sm px-md py-md text-caption text-muted-foreground" data-tasks-empty="true" data-tool-cell-empty={tool ? "true" : undefined}>
      <p>{tool ? t("taskLens.tool.empty") : t("taskLens.empty")}</p>
      {tool ? null : <Button variant="outline" size="sm" onClick={() => actions.openStartPanel()} data-tasks-new-agent="true"><PlusIcon />{t("taskLens.newAgent")}</Button>}
    </div>
  );
}

/** No project on the device (B42): the first step, with Add project and its chord where the host has one. */
function NoProject({ actions }: { actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const chord = commandLabel("new_workspace");
  return (
    <div className="flex flex-col items-start gap-sm px-md py-md text-caption text-muted-foreground" data-tasks-no-project="true">
      <p>{t("firstRun.home.noProject")}</p>
      <Hint label={t("taskLens.addProject")} shortcut={chord || null}>
        <Button variant="outline" size="sm" onClick={() => actions.openAddProject()} data-tasks-add-project="true"><PlusIcon />{t("taskLens.addProject")}</Button>
      </Hint>
    </div>
  );
}

/** A row as the list draws it: a task with its tree, or an item with no agent row of its own. */
type DrawnRow = { kind: "task"; tree: { entry: TaskEntry; lines: SidebarTreeLine[] } } | { kind: "item"; own: OwnAsk };

const TaskGroups = memo(function TaskGroups({ list, view, showProject, byPane, agents, folds, focusedPane, disabled, actions }: {
  list: ReturnType<typeof taskList>; view: TaskView; showProject: boolean; byPane: ReadonlyMap<string, AgentRow>; agents: readonly AgentRow[]; folds: string[]; focusedPane: string | null; disabled: boolean; actions: Actions;
}) {
  const { t } = useInterfaceTranslation();
  const [shownAll, setShownAll] = useState<ReadonlySet<string>>(NO_PANES);
  // The resting and cleanup folds open in place for this page only (B5); the
  // page keeps them, so the ⌥n numbers read the same drawn order.
  const tool = useContext(InToolCell);
  const foldsOpen = useUiStore((s) => s.taskFoldsOpen);
  const toggleFold = useUiStore((s) => s.toggleTaskFold);
  const focusedRestFold = useMemo(() => {
    if (focusedPane === null) return null;
    const containsFocus = ({ card }: TaskEntry) => card.members.includes(focusedPane);
    if (view === "status") return list.resting.some(containsFocus) ? taskFoldKey("rest", "") : null;
    const group = list.groups.find((group) => group.resting.some(containsFocus));
    return group ? taskFoldKey("rest", group.key) : null;
  }, [focusedPane, list, view]);
  // Entering a resting task reveals it, including a focused descendant.
  // Read the current folds only on entry or a change of the containing fold:
  // an explicit collapse must survive snapshots while focus stays here.
  useLayoutEffect(() => {
    if (focusedRestFold !== null && !useUiStore.getState().taskFoldsOpen.includes(focusedRestFold)) toggleFold(focusedRestFold);
  }, [focusedPane, focusedRestFold, toggleFold]);
  const openFolds = useMemo(() => new Set(foldsOpen), [foldsOpen]);
  const opened = useMemo(() => new Set(folds), [folds]);
  const shown = taskSections(list, view, openFolds);
  // An ⌥ hold numbers the task rows top to bottom, nine at most, and ⌥n opens that row (electron-digit-shortcuts-hints D-02).
  const numbered = useUiStore((s) => s.hint === "agents");
  const numbers = numbered ? numberedPanes(drawnTasks(shown).map(({ agent }) => agent.pane_id)) : null;
  const siblings = useShellStore((s) => siblingsShown(s.rest));
  const treesOf = (entries: TaskEntry[]) => entries.map((entry) => ({ entry, lines: sessionTreeLines(entry.agent, byPane, opened, shownAll, siblings) }));
  // A band's rows and 쉬는 중's, its tasks with their trees and the items with no agent row among them.
  const withTrees = (entries: TaskEntry[], rows: BandRow[]) => { const trees = treesOf(entries); return { trees, rows: rows.map((row): DrawnRow => (row.kind === "item" ? row : { kind: "task", tree: trees[entries.indexOf(row.entry)]! })) }; };
  const sections = shown.sections.map(({ group, resting, rests, cleanup, archived }) => ({ group, bands: group.bands.map((band) => ({ state: band.state, ...withTrees(band.entries, band.rows) })), resting: withTrees(resting, restingRows(resting, rests)), cleanup: treesOf(cleanup), archived }));
  const restingTrees = withTrees(shown.resting, restingRows(shown.resting, shown.rests));
  const cleanupTrees = treesOf(shown.cleanup);
  const drawn = new Set([...sections.flatMap(({ bands, resting, cleanup }) => [...bands.flatMap((band) => band.trees), ...resting.trees, ...cleanup]), ...restingTrees.trees, ...cleanupTrees]
    .flatMap(({ lines }) => lines.flatMap((line) => (line.kind === "agent" ? [line.row.agent.pane_id] : []))));
  const selected = sidebarFocusPane(focusedPane, agents, drawn);
  // The selected row comes into view when the row standing for the focus
  // changes, and never while it stays the one revealed, so a list the
  // operator scrolled stays where they left it (B13).
  const lists = useRef<HTMLDivElement>(null);
  const revealed = useRef<string | null>(null);
  useLayoutEffect(() => {
    if (selected === null) { revealed.current = null; return; }
    const row = lists.current?.querySelector<HTMLElement>('[data-selected="true"]');
    const scroller = row?.closest<HTMLElement>("[data-task-scroll]");
    if (selected === revealed.current || !row || !scroller) return;
    revealed.current = selected;
    revealRow(scroller, [row], row);
  }, [selected]);
  const showAll = (parent: string) => setShownAll((before) => new Set(before).add(parent));
  const rows = (trees: ReturnType<typeof treesOf>) => trees.map(({ entry, lines }) => (
    <TaskTree key={entry.card.root} entry={entry} lines={lines} byPane={byPane} opened={opened} selected={selected} number={numbers ? numberOf(numbers, entry.agent.pane_id) : null} showProject={showProject} disabled={disabled} actions={actions} onShowAll={showAll} />
  ));
  const archivedList = (entries: ArchivedEntry[]) => entries.map((entry) => <ArchivedRow key={entry.row.id} entry={entry} showProject={showProject} disabled={disabled} actions={actions} />);
  const item = (own: OwnAsk) => (own.kind === "mission"
    ? <SidebarMissionRow key={ownAskKey(own)} motionKey={askMotion(own)} ask={own.ask} inset={MISSION_INSET} actions={actions} place={showProject} data-task-focus="row" />
    : own.kind === "automation"
      ? <SidebarAutomationRow key={ownAskKey(own)} motionKey={askMotion(own)} ask={own.ask} inset={MISSION_INSET} actions={actions} data-task-focus="row" />
      : own.kind === "desk"
        ? <SidebarDeskAskRow key={ownAskKey(own)} motionKey={askMotion(own)} ask={own.ask} inset={MISSION_INSET} actions={actions} data-task-focus="row" />
        : <SidebarAutomationLookRow key={ownAskKey(own)} motionKey={askMotion(own)} look={own.ask} rest={own.kind === "automation_rest"} inset={MISSION_INSET} actions={actions} data-task-focus="row" />);
  const drawRows = (drawnRows: DrawnRow[]) => drawnRows.map((row) => (row.kind === "item" ? item(row.own) : rows([row.tree])[0]));
  // In 상태별 a section draws no box of its own, so its head sticks beside the
  // heads of the groups above it rather than leaving with its rows: each head
  // stacks under the ones already passed, and pressing one goes back to its rows.
  const drawSection = ({ group, bands, resting, cleanup, archived }: (typeof sections)[number], stack: number) => (
    <section key={group.key} className={view === "status" ? "contents" : undefined} data-task-group={group.state ?? group.project?.id ?? ""} aria-label={groupName(group, tool, t)}>
      <GroupHead group={group} stack={stack} />
      {bands.map((band) => (
        <Fragment key={band.state}>
          {view === "project" ? <BandHead group={group.key} state={band.state} /> : null}
          <ul className="flex min-w-0 flex-col" aria-label={view === "project" ? groupLabel(band.state, tool, t) : undefined} data-task-band-list={view === "project" ? band.state : undefined}>
            {drawRows(band.rows)}
          </ul>
        </Fragment>
      ))}
      {view === "project" ? <Folds group={group} resting={drawRows(resting.rows)} cleanup={rows(cleanup)} archived={archivedList(archived)} open={openFolds} onToggle={toggleFold} /> : null}
      {/* A connected machine's own rows of the same state follow this computer's (PRD device-connect-iroh D-50, B49). */}
      {!tool && view === "status" && (group.state === "needs_you" || group.state === "done") ? <ul className="flex min-w-0 flex-col"><PeerWorkRows group={group.state} actions={actions} treeIndent /></ul> : null}
    </section>
  );
  // A state this computer has no row in is still drawn for another machine's rows, in its place among the states.
  const peerOnly = (state: "needs_you" | "done") => (!tool && (view !== "status" || !sections.some((section) => section.group.state === state)) ? <PeerSection key={`peer:${state}`} state={state} actions={actions} /> : null);
  // One list scrolls everything: 내 차례 and 읽을 것 are its first sections, like the
  // projects tree's Needs You and Done, and scroll away with the rest. Their heads
  // stay, stacked under the ones already passed, so a scrolled list still says what
  // is above it and pressing a head goes back to its rows.
  const statusFolds = view === "status" ? [list.resting.length + list.rests.length, list.cleanup.length, list.archived.length].filter((count) => count > 0).length : 0;
  return (
    <div ref={lists} className={cn("flex min-h-0 flex-1 flex-col", disabled && "opacity-(--opacity-disabled)")} data-task-list="true" onKeyDown={moveFocus}>
      <div className="min-h-0 flex-1 overflow-y-auto px-sm pb-md" style={view === "status" ? stackPadding(sections.length + statusFolds) : undefined} data-task-scroll="list">
        <ListMotion root={lists}>
          {peerOnly("needs_you")}
          {peerOnly("done")}
          {sections.map(drawSection)}
          {view === "status" ? <Folds group={{ key: "", resting: list.resting, rests: list.rests, cleanup: list.cleanup, archived: list.archived }} resting={drawRows(restingTrees.rows)} cleanup={rows(cleanupTrees)} archived={archivedList(shown.archived)} open={openFolds} onToggle={toggleFold} stackFrom={sections.length} /> : null}
        </ListMotion>
      </div>
    </div>
  );
}, (before, after) => before.list === after.list && before.view === after.view && before.showProject === after.showProject && before.byPane === after.byPane && before.folds === after.folds && before.focusedPane === after.focusedPane && before.disabled === after.disabled && before.actions === after.actions);

/** Another machine's rows of a state this computer has none in: the state's name, their count and the rows (PRD device-connect-iroh D-50). */
function PeerSection({ state, actions }: { state: "needs_you" | "done"; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const count = usePeerRows(state).length;
  if (count === 0) return null;
  const name = groupLabel(state, false, t);
  return (
    <section data-task-group={state} data-peer-section={state} aria-label={name}>
      <h3 className={cn("flex h-(--size-sidebar-section-header) items-center gap-xs px-xs text-micro font-medium text-subtle-foreground", state === "needs_you" && "text-warning")}>
        <span>{name}</span>
        <span className="tabular-nums">{count}</span>
      </h3>
      <ul className="flex min-w-0 flex-col">
        <PeerWorkRows group={state} actions={actions} treeIndent />
      </ul>
    </section>
  );
}

function groupName(group: TaskGroup, tool: boolean, t: TFunction<"translation">): string {
  return group.project?.label ?? (group.state ? groupLabel(group.state, tool, t) : "");
}

/**
 * The small state label over each band of a 프로젝트별 group, where its rows
 * change state (status-marks B32): grey like the folds, 내 차례 in the warning
 * colour, out of the arrow keys' way; the band's list carries the name.
 */
function BandHead({ group, state }: { group: string; state: TaskGroupState }) {
  const { t } = useInterfaceTranslation();
  const tool = useContext(InToolCell);
  return (
    <div aria-hidden="true" data-task-band={state} data-motion-key={motionKey("band", group, state)} className={cn("px-xs pt-xs pb-xxs text-micro text-muted-foreground", state === "needs_you" && !tool && "text-warning")}>
      {groupLabel(state, tool, t)}
    </div>
  );
}

const STICKY_TASK_HEAD = "sticky z-20 h-(--size-sidebar-section-header) bg-sidebar";

/** Where the `stack`th sticky head of a scrolling part stands: under the heads above it. */
function stackTop(stack: number): CSSProperties {
  return { top: `calc(var(--size-sidebar-section-header) * ${stack})` };
}

/** A part's scroll padding under its `count` stacked heads, so a row brought into view is never under them. */
function stackPadding(count: number): CSSProperties {
  return { scrollPaddingTop: `calc(var(--size-sidebar-section-header) * ${count})` };
}

/**
 * Brings a stacked head's rows back: the part scrolls until the first row
 * under the head stands right below the head's own place in the stack.
 */
function goToHead(head: HTMLElement, stack: number) {
  const scroller = head.closest<HTMLElement>("[data-task-scroll]");
  const first = head.nextElementSibling;
  if (!scroller || !(first instanceof HTMLElement)) return;
  const top = scroller.scrollTop + first.getBoundingClientRect().top - scroller.getBoundingClientRect().top - (stack + 1) * head.offsetHeight;
  scroller.scrollTo({ top: Math.max(0, top) });
}

/**
 * A group's state and count stay above its scrolling rows, stacked under the
 * heads of the groups already passed, and pressing one goes back to its rows;
 * project heads carry their counts by state (B4, B6).
 */
function GroupHead({ group, stack }: { group: TaskGroup; stack: number }) {
  const { t } = useInterfaceTranslation();
  const tool = useContext(InToolCell);
  // A connected machine's own rows of the state are drawn under it, so the head counts them too (PRD device-connect-iroh D-50).
  const peerGroup = !tool && (group.state === "needs_you" || group.state === "done") ? group.state : null;
  const peers = usePeerRows(peerGroup ?? "needs_you");
  if (group.state) {
    const name = groupLabel(group.state, tool, t);
    const count = rowCount(group.bands) + (peerGroup ? peers.length : 0);
    return (
      <h3 data-section-sticky="true" className={STICKY_TASK_HEAD} style={stackTop(stack)} data-task-group-head={group.state} data-motion-key={motionKey("head", group.key)}>
        <RowButton data-task-focus="group" aria-label={`${name} ${count}`} onClick={(event) => goToHead(event.currentTarget.parentElement!, stack)}
          className={cn("h-full rounded-xs text-micro font-medium text-subtle-foreground outline-none focus-visible:ring-1 focus-visible:ring-ring", group.state === "needs_you" && !tool && "text-warning")}>
          <span>{name}</span>
          <span className="tabular-nums">{count}</span>
        </RowButton>
      </h3>
    );
  }
  const counts = TASK_GROUPS.filter((state) => group.counts[state]);
  return (
    <h3 tabIndex={-1} data-task-focus="group" className="flex min-w-0 items-center gap-sm rounded-xs px-xs pt-sm pb-xs text-caption font-semibold text-foreground outline-none focus-visible:ring-1 focus-visible:ring-ring" data-task-group-head="project" data-motion-key={motionKey("head", group.key)}>
      <span className="min-w-0 flex-1 truncate" title={group.project?.path}>{group.project?.label ?? t("taskLens.outsideProjects")}</span>
      {counts.map((state: TaskGroupState) => (
        <span key={state} className={cn("shrink-0 text-micro font-normal", state === "needs_you" && !tool ? "text-warning" : "text-muted-foreground")}>
          {groupLabel(state, tool, t)} {group.counts[state]}
        </span>
      ))}
    </h3>
  );
}

/**
 * `쉬는 중 N ›`, `정리할 것 N ›` and, last, `보관됨 N ›` (B5; PRD session-archive B14, B15): folded, opened in place, closed with
 * `접기`. Each fold's rows come drawn, nothing while it is folded (`taskSections`); 쉬는 중 counts its items with its tasks.
 */
function Folds({ group, resting, cleanup, archived, open, onToggle, stackFrom = null }: {
  group: Pick<TaskGroup, "key" | "resting" | "rests" | "cleanup" | "archived">;
  resting: ReactNode;
  cleanup: ReactNode;
  archived: ReactNode;
  open: ReadonlySet<string>;
  onToggle: (key: string) => void;
  /** In 상태별, the place in the stack of sticky heads the first fold button takes; null where the folds do not stick. */
  stackFrom?: number | null;
}) {
  const { t } = useInterfaceTranslation();
  const counts = [group.resting.length + group.rests.length, group.cleanup.length, group.archived.length];
  const fold = (kind: "rest" | "cleanup" | "archived", count: number, drawn: ReactNode) => {
    if (count === 0) return null;
    const key = taskFoldKey(kind, group.key);
    const expanded = open.has(key);
    const index = ["rest", "cleanup", "archived"].indexOf(kind);
    // Folded, its line stands for the rows it holds, so a row that leaves it slides out from there (`ListMotion`).
    const holds = expanded ? undefined : (kind === "rest" ? [...group.resting.map(taskMotion), ...group.rests.map(askMotion)] : kind === "cleanup" ? group.cleanup.map(taskMotion) : []).join(" ");
    const stack = stackFrom === null ? null : stackFrom + counts.slice(0, index).filter((n) => n > 0).length;
    return (
      <div data-task-fold={kind} className={stack === null ? undefined : "contents"}>
        <Button variant="text" size="inline" data-task-focus="fold" data-motion-key={motionKey("fold", key)} data-motion-holds={holds || undefined} data-section-sticky={stack === null ? undefined : "true"} aria-expanded={expanded} onClick={() => onToggle(key)} style={stack === null ? undefined : stackTop(stack)} className={cn("w-full justify-start px-xs py-xs text-micro", stack !== null && STICKY_TASK_HEAD)}>
          {expanded ? <ChevronDownIcon aria-hidden="true" className="size-(--size-icon-sm)" /> : <ChevronRightIcon aria-hidden="true" className="size-(--size-icon-sm)" />}
          <span>{t(kind === "rest" ? "taskLens.fold.resting" : kind === "cleanup" ? "taskLens.fold.cleanup" : "archive.fold", { count })}</span>
        </Button>
        {expanded ? <>
          <ul className="flex min-w-0 flex-col">{drawn}</ul>
          <Button variant="text" size="inline" data-task-focus="fold-close" data-motion-key={motionKey("fold-close", key)} onClick={() => onToggle(key)} className="ml-lg px-xs py-xxs text-micro">{t("taskLens.fold.close")}</Button>
        </> : null}
      </div>
    );
  };
  return <>{fold("rest", counts[0]!, resting)}{fold("cleanup", counts[1]!, cleanup)}{fold("archived", counts[2]!, archived)}</>;
}

/** A task's row and, through every opened row, its descendants (B10). */
function TaskTree({ entry, lines, byPane, opened, selected, number, showProject, disabled, actions, onShowAll }: { entry: TaskEntry; lines: SidebarTreeLine[]; byPane: ReadonlyMap<string, AgentRow>; opened: ReadonlySet<string>; selected: string | null; number: number | null; showProject: boolean; disabled: boolean; actions: Actions; onShowAll: (parent: string) => void }) {
  const { agent } = entry;
  // A row with children or subagents of its own opens to show them.
  const openOf = (of: AgentRow) => (childrenOf(of, byPane).length > 0 || (of.subagents ?? 0) > 0 ? opened.has(of.pane_id) : null);
  return <>
    <TaskRow entry={entry} open={openOf(agent)} selected={selected === agent.pane_id} number={number} showProject={showProject} disabled={disabled} actions={actions} />
    {lines.slice(1).map((line) => {
      if (line.kind === "more") return <TreeMoreRow key={`more:${line.parent}`} line={line} onShowAll={onShowAll} />;
      if (line.kind === "subagent") return <SubagentTreeRow key={`subagent:${line.parent}:${line.subagent.id}`} line={line} />;
      if (line.kind === "subagents-more") return <SubagentTreeRow key={`subagents-more:${line.parent}`} line={line} />;
      const child = line.row.agent;
      const parent = (child.lineage_parent_pane_id ? byPane.get(child.lineage_parent_pane_id) : undefined) ?? agent;
      return <ChildRow key={child.pane_id} parent={parent} child={child} depth={line.row.depth} place={line.place} open={openOf(child)} selected={selected === child.pane_id} disabled={disabled} actions={actions} workspace={entry.project?.id ?? null} />;
    })}
  </>;
}

/** A task's row; `number` is the digit an ⌥ hold shows on it, floating at its top right over the time, moving nothing. */
function TaskRow({ entry, open, selected, number, showProject, disabled, actions }: { entry: TaskEntry; open: boolean | null; selected: boolean; number: number | null; showProject: boolean; disabled: boolean; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const { agent, card, project } = entry;
  const session = useMemo(() => sessionOfAgent(agent), [agent]);
  // A row's press while Desk is in front opens the session beside Desk; a ⌘-click its tab (PRD desk-2-ui B3-B5).
  const go = (event?: { metaKey: boolean; ctrlKey: boolean }) => { if (!disabled) actions.openSidebarRow(agent.pane_id, { tab: Boolean(event?.metaKey || event?.ctrlKey) }); };
  const beside = useBesideDesk(agent.pane_id);
  // Pressed on the row, the record opens in this agent's own slot (operator decision 2026-11-09).
  const record = session ? () => actions.openSessionRecord(session, { pane: agent.pane_id }) : null;
  const toggle = () => actions.toggleSessionTree(agent.pane_id);
  // The ⋯ and a right-click on the row open the same menu (PRD session-archive B1, D-27).
  // The core refuses to resolve work that runs or waits, or an approval prompt (`sessions::resolve_refusal`), so the menu does not offer it.
  const resolvable = !agent.resolved && !turnWorks(agent) && agent.group !== "working" && agent.demand !== "approval";
  const menu = useTaskMenu(agent, record, go, resolvable, disabled, actions, true);
  // The row's own mark words, as the sidebar row says them (status-marks B3, B33); a fold's rows say the fold.
  // A task waiting in 다시 볼 것 wears the ★ in its mark's slot (PRD revisit-group B6). A read ask rests in
  // 쉬는 중 with a dimmed turn mark and a resting row's grey line; the mark says it was read, so no word repeats it
  // (operator decision 2026-11-23, replacing needs-you-cleanup B10).
  // The small ★ after the title steps aside where the time's slot shows the ☆/★ button, so the row never draws two.
  const starMark = card.state === "revisit";
  const read = card.read === true;
  const revisitWords = starMark || starred(agent) ? t("taskLens.revisit.starred") : read ? t("taskLens.revisit.readAsk") : null;
  const words = [card.state === "resting" || card.state === "cleanup" ? t(`taskLens.state.${card.state}`) : markWords(t, agent), revisitWords].filter(Boolean).join(" · ");
  const sentence = rowSentence(t, agent);
  const names = useShellStore((s) => automationNames(s.automations));
  // The visible second line follows the button and is read after it, so the name leaves the sentence to it.
  const name = [agent.identity_label, entry.device, forkLabel(t, agent), agentWithProfile(t, agent), recordWords(t, agent), agent.record_summary, words, hideAiWords(t, agent.hide_ai, names, agent.request?.pull_requests)].filter(Boolean).join(", ");
  return (
    <EntryContextMenu asChild label={t("taskLens.more", { name: agent.identity_label })} title={agent.identity_label} items={menu.items} onSelect={menu.select} disabled={disabled} data-task-context={agent.pane_id}>
    <li className={cn("group/task group/turn relative flex min-w-0 items-stretch rounded-xs pr-xs", !disabled && "cursor-pointer", selected ? "bg-selected" : "hover:bg-accent focus-within:bg-accent", rowDimmed(agent) && "opacity-(--opacity-dimmed)")}
      data-task-row={agent.pane_id} data-motion-key={taskMotion(entry)} data-task-state={card.state} data-task-read={read ? "true" : undefined} data-selected={selected ? "true" : undefined} onClick={go}>
      <TreeChevron name={agent.identity_label} open={open} onToggle={toggle} hangs={false} disabled={disabled} data-task-chevron={agent.pane_id} />
      <div className="flex min-w-0 flex-1 flex-col gap-xs py-xs pl-xs">
        <div className="flex min-h-(--size-sidebar-line) min-w-0 items-center gap-xs">
          <button type="button" data-task-focus="row" disabled={disabled} aria-current={selected || beside ? "true" : undefined} data-desk-beside={beside ? "true" : undefined} aria-expanded={open ?? undefined} aria-label={name}
            title={[beside ? t("desk.room.besideHint") : null, agent.identity_label, agentWithProfile(t, agent), recordWords(t, agent), agent.record_summary, words, sentence].filter(Boolean).join("\n")}
            onClick={(event) => { event.stopPropagation(); go(event); }}
            onKeyDown={(event) => rowKey(event, open, toggle, record)}
            className="flex min-w-0 flex-1 items-center gap-xs text-left outline-none focus-visible:ring-1 focus-visible:ring-ring disabled:opacity-50">
            {starMark ? <RevisitStar slot /> : read ? <StatusMark mark="turn" read human={agent.human_turn !== undefined} /> : <StatusMark mark={agent.mark} human={agent.human_turn !== undefined} className={markTone(agent)} />}
            <AgentRowMark kind={agent.agent_kind} automation={automationBadge(agent)} hideAi={agent.hide_ai && !automationRun(agent) ? "card" : null} bot={botStarter(agent)} profile={agent.profile} />
            <AgentRecordTitle agent={agent} className="text-caption font-medium" />
            <AgentForkMark agent={agent} />
            {starred(agent) && !starMark ? <RevisitStar className="group-hover/task:hidden group-focus-within/task:hidden hoverless:hidden" /> : null}
          </button>
          {entry.device ? <DeviceChip label={entry.device} className="max-w-2/5" /> : null}
          <AgentPrMark agent={agent} pulls={rowPulls(agent)} disabled={disabled} onOpen={(pull) => actions.openSessionPullRequest({ workspace_id: project?.id ?? null, url: pull.url, number: pull.number, reference: pull.reference }, { pane: agent.pane_id })} onExternal={(pull) => actions.openLink(pull.url, true)} />
          <MissionChip agent={agent} onOpen={(id) => actions.openMission(id, { pane: agent.pane_id })} />
          <TimeSlot agent={agent} since={waitedSince(entry)} record={record} menu={menu} revisit={{ on: starred(agent), disabled, actions }} />
        </div>
        <SecondLine entry={entry} showProject={showProject} actions={actions} />
      </div>
      {number !== null ? <Keycap number={number} /> : null}
    </li>
    </EntryContextMenu>
  );
}

type ArchivedMenuId = "record" | "resume" | "check" | "delete";

/**
 * An archived session in `보관됨` (PRD session-archive B14-B18): its title,
 * the project in 상태별, its PR marks and how long ago it was archived, with
 * no status mark because nothing runs. Pressing it opens its record; ⋯ and a
 * right-click offer 기록 보기 · 이어가기 · 보관함에서 지우기…, and 상태 확인
 * while the core cannot say whether its close finished.
 */
function ArchivedRow({ entry, showProject, disabled, actions }: { entry: ArchivedEntry; showProject: boolean; disabled: boolean; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const { row, project } = entry;
  const [root] = row.members;
  const [open, setOpen] = useState(false);
  const indent = detailIndent(useAgentLogosShown());
  // A row of a device that is gone keeps its record and its delete; resuming waits for the device (B13).
  const away = useShellStore((s) => row.device_id !== localDeviceId(s.rest) && !deviceConnected(s.rest, row.device_id));
  if (!root) return null;
  const record = () => actions.openSessionRecord(root.session);
  const pending = row.phase === "archiving" || row.phase === "deleting" || row.members.some((member) => member.resume === "queued" || member.resume === "starting");
  const failed = row.members.some((member) => member.resume === "failed");
  const state = row.phase === "deleting" ? t("archive.deleting") : row.phase === "archiving" ? t("archive.archiving") : row.phase === "unknown" ? t("archive.unknown")
    : row.members.some((member) => member.resume === "queued" || member.resume === "starting") ? t("archive.resuming") : failed ? t("archive.resumeFailed") : null;
  const parts = prMarkParts(row.members.flatMap((member) => member.pulls));
  const items = (): MenuEntry<ArchivedMenuId>[] => [
    { id: "record", icon: "record", label: t("taskLens.menu.record"), unavailable: null, shortcut: "Space" },
    { id: "resume", icon: "resume", label: t("archive.resume"), unavailable: disabled || pending || away || row.phase === "unknown" ? "" : null },
    ...(row.phase === "unknown" ? [{ id: "check" as const, icon: "refresh" as const, label: t("workspace.checkStatus"), unavailable: disabled || away ? "" : null }] : []),
    { id: "delete", icon: "delete", label: t("archive.menu.delete"), unavailable: disabled || pending ? "" : null, separated: true, destructive: true },
  ];
  const select = (id: ArchivedMenuId) => {
    if (id === "record") return record();
    if (id === "resume") return actions.resumeArchived(row.id);
    if (id === "check") return actions.checkArchived(row.id);
    return actions.deleteArchived(row.id);
  };
  const label = t("taskLens.more", { name: root.title });
  return (
    <EntryContextMenu asChild label={label} title={root.title} items={items} onSelect={select} data-archived-context={row.id}>
      <li className={cn("group/task relative flex min-w-0 cursor-pointer items-stretch rounded-xs pr-xs hover:bg-accent focus-within:bg-accent", (pending || away) && "opacity-(--opacity-dimmed)")}
        data-archived-row={row.id} data-motion-key={motionKey("archived", row.id)} data-archived-phase={row.phase} data-archived-resume={failed ? "failed" : pending ? "pending" : undefined} onClick={record}>
        <TreeChevron name={root.title} open={null} onToggle={() => {}} hangs={false} />
        <div className="flex min-w-0 flex-1 flex-col gap-xs py-xs pl-xs">
          <div className="flex min-h-(--size-sidebar-line) min-w-0 items-center gap-xs">
            <button type="button" data-task-focus="row" aria-label={[root.title, agentProductName(root.agent_kind), t("archive.state"), row.starred ? t("taskLens.revisit.starred") : null, state].filter(Boolean).join(", ")}
              title={[root.title, agentProductName(root.agent_kind), root.last_line].filter(Boolean).join("\n")}
              onClick={(event) => { event.stopPropagation(); record(); }}
              onKeyDown={(event) => { if (event.key === " ") { event.preventDefault(); record(); } }}
              className="flex min-w-0 flex-1 items-center gap-xs text-left outline-none focus-visible:ring-1 focus-visible:ring-ring">
              <AgentRowMark kind={root.agent_kind} hideAi={null} />
              <span className="min-w-0 truncate text-caption font-medium text-muted-foreground">{root.title}</span>
              {row.starred ? <RevisitStar /> : null}
            </button>
            {parts ? <PartsMark parts={parts} /> : null}
            <MissionChip agent={{ session: root.session }} onOpen={(id) => actions.openMission(id)} />
            <span className="flex shrink-0 items-center" onClick={(event) => event.stopPropagation()}>
              <Elapsed since={row.archived_at_unix_ms} className={cn("text-micro text-muted-foreground tabular-nums", resting(open))} />
              <span data-row-actions="" className={cn("items-center gap-xxs", revealed(open))}>
                <EntryDropdown label={label} title={root.title} items={items} onSelect={select} onOpenChange={setOpen} data-archived-menu={row.id}
                  trigger={
                    <Button variant="row-action" size="icon-xs" aria-label={label} data-archived-more={row.id}>
                      <EllipsisIcon />
                    </Button>
                  } />
              </span>
            </span>
          </div>
          {showProject || state ? (
            <div className={cn(indent, "flex min-w-0 items-baseline gap-xs text-micro")} data-archived-line="">
              {showProject ? <span className="shrink-0 text-muted-foreground" data-task-project={project?.id ?? row.project_root}>{project?.label ?? row.project_label}</span> : null}
              {state ? <span className={cn("min-w-0 truncate", failed ? "text-destructive" : "text-subtle-foreground")}>{state}</span> : null}
            </div>
          ) : null}
        </div>
      </li>
    </EntryContextMenu>
  );
}

type TaskMenuId = "record" | "pane" | "revisit" | "put_away" | "resolve" | "archive" | "close";
type TaskMenu = { items: () => MenuEntry<TaskMenuId>[]; select: (id: TaskMenuId) => void };

/**
 * A row's menu (B15, B18; PRD session-archive B1): 기록 보기 · pane으로 ·
 * Resolve and, on a root task, 세션 보관, disabled with why where Hide cannot
 * archive it now; last, 세션 닫기, the pane menu's close for the row's pane.
 */
function useTaskMenu(agent: AgentRow, record: (() => void) | null, onPane: () => void, resolvable: boolean, disabled: boolean, actions: Actions, root: boolean): TaskMenu {
  const { t } = useInterfaceTranslation();
  const items = (): MenuEntry<TaskMenuId>[] => {
    const entries: MenuEntry<TaskMenuId>[] = [
      { id: "record", icon: "record", label: t("taskLens.menu.record"), unavailable: record ? null : "", shortcut: "Space" },
      { id: "pane", icon: "terminal", label: t("taskLens.menu.pane"), unavailable: disabled ? "" : null, shortcut: "↩" },
    ];
    // Before 해결 and 세션 보관 on a root task (PRD revisit-group D-08, B9); a read ask also offers 치우기, which
    // puts it away until the agent asks something new, the row then resting like any other (needs-you-cleanup B15).
    if (root) entries.push(revisitEntry(agent, disabled, t));
    if (root && readAsk(agent)) entries.push({ id: "put_away", icon: "put_away", label: t("taskLens.menu.putAway"), unavailable: disabled ? "" : null });
    if (resolvable) entries.push({ id: "resolve", icon: "check", label: t("agentSessions.resolve"), unavailable: disabled ? "" : null });
    const archive = root ? archiveOffer(useShellStore.getState().rest, agent, t) : { kind: "hidden" as const };
    if (archive.kind === "offered") entries.push({ id: "archive", icon: "archive", label: t("archive.menu.archive"), unavailable: archive.unavailable, separated: true });
    entries.push({ id: "close", icon: "close", label: t("taskLens.menu.close"), unavailable: disabled ? "" : null, separated: archive.kind !== "offered" });
    return entries;
  };
  const select = (id: TaskMenuId) => {
    if (id === "record") return record?.();
    if (id === "pane") return onPane();
    if (id === "revisit") return revisitOn(agent) ? actions.finishRevisit(agent.pane_id) : actions.starSession(agent.pane_id);
    if (id === "put_away") return actions.finishRevisit(agent.pane_id);
    if (id === "resolve") return actions.resolveSession(agent.pane_id);
    if (id === "close") return actions.closeSession(agent.pane_id);
    return actions.archiveSession(agent.pane_id);
  };
  return { items, select };
}

/** Whether the task wears the ★: its menu and button then say 다시 볼 것에서 빼기. */
function revisitOn(agent: AgentRow): boolean {
  return agent.revisit?.starred === true;
}

/** An ask the operator read and has not answered, not put off with ☆: it rests in 쉬는 중 (operator decision 2026-11-23). */
function readAsk(agent: AgentRow): boolean {
  return agent.revisit?.read_ask === true && !agent.revisit.starred;
}

function revisitEntry(agent: AgentRow, disabled: boolean, t: TFunction<"translation">): MenuEntry<TaskMenuId> {
  const on = revisitOn(agent);
  return { id: "revisit", icon: on ? "unstar" : "star", label: t(on ? "taskLens.menu.revisitDone" : "taskLens.menu.revisit"), unavailable: disabled ? "" : null, separated: true };
}

/**
 * The ☆/★ beside the record button (PRD revisit-group D-08, B8): ☆ stars the
 * task and ★, drawn only on a starred one, is 다시 볼 것에서 빼기. On an ask,
 * ☆ reads it and puts it off to 다시 볼 것 (needs-you-cleanup B13); the ⋯
 * menu's 치우기 puts a read ask away.
 */
function RevisitButton({ agent, on, disabled, actions }: { agent: AgentRow; on: boolean; disabled: boolean; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const label = t(on ? "taskLens.menu.revisitDone" : "taskLens.menu.revisit");
  return (
    <Hint label={label}>
      <Button variant="row-action" size="icon-xs" aria-label={label} aria-pressed={on} disabled={disabled} data-task-revisit={agent.pane_id}
        className={cn(on && "text-warning hover:text-warning")}
        onClick={() => (on ? actions.finishRevisit(agent.pane_id) : actions.starSession(agent.pane_id))}>
        <StarIcon className={cn(on && "fill-current")} />
      </Button>
    </Hint>
  );
}

/**
 * A row's buttons take the time's place in the line under the pointer or
 * focus, and while their menu is open: at rest the row keeps only its time's
 * width, and on hover the title gives way, so the buttons never cover the PR
 * mark or mission chip the pointer is heading for. An input with no hover
 * always shows the buttons.
 */
const revealed = (open: boolean) => (open ? "flex" : "hidden group-hover/task:flex group-focus-within/task:flex hoverless:flex");
const resting = (open: boolean) => (open ? "hidden" : "group-hover/task:hidden group-focus-within/task:hidden hoverless:hidden");

/**
 * The time a row shows: in 내 차례 how long its ask has waited and on a read
 * ask in 쉬는 중 since when it asks, the times the asks are ordered by, so the
 * times read in order down the list (operator decisions 2026-11-14,
 * 2026-11-23); elsewhere its latest actual prompt.
 */
function waitedSince(entry: TaskEntry): number | null | undefined {
  if (entry.card.read || entry.card.state !== "needs_you") return restingSince(entry);
  return entry.agent.state.request_since ?? entry.agent.last_prompt_at_unix_ms;
}

/**
 * The time, and in its place under the pointer or focus the record button
 * and `⋯` (B15, B18).
 */
function TimeSlot({ agent, since = agent.last_prompt_at_unix_ms, record, menu, revisit }: { agent: AgentRow; since?: number | null | undefined; record: (() => void) | null; menu: TaskMenu; revisit?: { on: boolean; disabled: boolean; actions: Actions } }) {
  const { t } = useInterfaceTranslation();
  const [open, setOpen] = useState(false);
  return (
    <span className="flex shrink-0 items-center" onClick={(event) => event.stopPropagation()}>
      <Elapsed since={since} data-agent-elapsed="true" className={cn("text-micro text-muted-foreground tabular-nums", resting(open))} />
      <span data-row-actions="" className={cn("items-center gap-xxs", revealed(open))}>
        {revisit ? <RevisitButton agent={agent} {...revisit} /> : null}
        {record ? (
          <Hint label={t("taskLens.menu.record")} shortcut="Space">
            <Button variant="row-action" size="icon-xs" aria-label={t("taskLens.menu.record")} data-task-record={agent.pane_id} onClick={record}>
              <FileTextIcon />
            </Button>
          </Hint>
        ) : null}
        <EntryDropdown label={t("taskLens.more", { name: agent.identity_label })} title={agent.identity_label} items={menu.items} onSelect={menu.select} onOpenChange={setOpen} data-task-menu={agent.pane_id}
          trigger={
            <Button variant="row-action" size="icon-xs" aria-label={t("taskLens.more", { name: agent.identity_label })} data-task-more={agent.pane_id}>
              <EllipsisIcon />
            </Button>
          } />
      </span>
    </span>
  );
}

/**
 * B8: the project's name in 상태별, then the question, the block's cause, the
 * label line or the unfinished work; none is drawn when there is nothing to say.
 * A read ask resting says its question in a resting row's grey.
 */
function SecondLine({ entry, showProject, actions }: { entry: TaskEntry; showProject: boolean; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const indent = detailIndent(useAgentLogosShown() || Boolean(entry.agent.hide_ai) || botStarter(entry.agent) !== null || Boolean(entry.agent.profile));
  const toolList = useContext(InToolCell);
  const { agent, card, project } = entry;
  const names = useShellStore((s) => automationNames(s.automations));
  // An automation run names its automation where a project would stand, its own folder being no project (PRD automations B15, B30).
  const origin = agent.hide_ai?.task?.kind === "automation" ? taskLine(t, agent.hide_ai.task, names) : null;
  const ask = card.state === "needs_you" ? agent.state.ask : null;
  const turn = card.state === "needs_you" && !ask ? agent.hide_ai?.turn : undefined;
  const parts: LineParts | null = ask ? askParts(t, ask) : turn ? { lead: null, text: homeTurnLine(t, turn, agent.request?.pull_requests), tail: null } : card.state === "resting" && !agent.state.session.unfinished && !card.read ? null : agentLineParts(t, agent);
  // In a tool's cell every row is the tool's, so none names it (PRD hide-external-control B40).
  const tool = toolList ? undefined : agent.tool;
  // What it opened rides its own chip, which opens it in focus mode, under whatever the line says: an ask, a run's result
  // or the agent's own line (operator decisions 2026-11-21, 2026-11-23).
  const look = agent.look ?? undefined;
  if (!parts && !(showProject && project) && !tool && !origin && !look) return null;
  // A person's turn says its kind and place as selectable text with its device, and Done under it (PRD ask-human B10, B19).
  const human = ask?.subject?.cause === "human_turn" && agent.human_turn ? agent.human_turn : null;
  return (
    <>
      <div className={cn(indent, "flex min-w-0 items-baseline gap-xs text-micro")} data-task-line={card.state}>
        <ToolLabel tool={tool} />
        {origin ? <span className="shrink-0 text-muted-foreground" data-task-origin="automation">{origin}</span> : showProject && project ? <span className="shrink-0 text-muted-foreground" data-task-project={project.id}>{project.label}</span> : null}
        {human && ask ? <AskLine ask={ask} copy={actions.copyText} className="min-w-0 flex-1 text-micro" /> : parts ? <RowLineText parts={parts} className={cn("min-w-0 flex-1", (toolList ? null : LINE_TONE[card.state]) ?? "text-subtle-foreground")} title={partsTitle(parts)} /> : null}
        {ask && !human ? <DecisionViewsCount subject={ask.subject} /> : null}
      </div>
      {human ? <HumanTurnDone turn={human} actions={actions} className={indent} /> : null}
      {look ? <div className={cn(indent, "flex min-w-0")}><LookChip look={look} onOpen={() => actions.openLook(agent.pane_id, look)} /></div> : null}
    </>
  );
}

/**
 * A row's line in its parts, as the sidebar's (status-marks B7, B10, B27,
 * B29, B31): a sleeping row has none, a waking, failed or unknown one says its
 * state, a waiting ring leads with 대기 and its cause, a stop leads with how
 * it ended and keeps the tail of what it left running (background tasks,
 * children still working); work in progress says its sentence. A View to
 * look at is never the line: its chip under the line names and counts it
 * (operator decision 2026-11-23).
 */
function agentLineParts(t: ReturnType<typeof useInterfaceTranslation>["t"], agent: AgentRow): LineParts | null {
  const own = stateLine(agent);
  if (own === null) return null;
  const row = own ?? rowLine(agent);
  // The View's turn outranks a request on the line, an external tool's question, which is no line of the operator's (PRD
  // hide-external-control B29): the row says nothing beside its chip.
  if (!own && agent.mark === "look" && row?.mode === "request") return null;
  if (own || row?.mode === "waiting" || row?.mode === "request") return lineParts(t, withoutLook(agent), row!);
  const text = agent.state.session.line;
  // With no sentence (Hide AI off, or its answer not in yet), the read questions still waiting behind the news are the line.
  if (!text && !agent.asks_behind) return null;
  return { lead: agent.mark === "going" || agent.mark === "waiting" ? null : leadWord(t, agent), text: text || null, tail: [leftTail(t, agent), asksBehindTail(t, agent)].filter(Boolean).join(" · ") || null };
}

const partsTitle = (parts: LineParts) => [parts.lead, parts.text, parts.tail].filter(Boolean).join(" · ");

/**
 * An opened row's descendant at any depth (B10, B11): its own chevron, PR
 * and, while folded, its marks; another checkout's branch on its own line,
 * another device's chip; a finished child's title is quiet.
 */
function ChildRow({ parent, child, depth, place, open, selected, disabled, actions, workspace }: { parent: AgentRow; child: AgentRow; depth: number; place: TreePlace; open: boolean | null; selected: boolean; disabled: boolean; actions: Actions; workspace: string | null }) {
  const { t } = useInterfaceTranslation();
  const session = useMemo(() => sessionOfAgent(child), [child]);
  // A primitive, so a snapshot that moves nothing of this row leaves it alone.
  const device = useShellStore((s) => {
    const own = child.device_id;
    return own !== parent.device_id && own !== localDeviceId(s.rest) ? machineName(s.rest?.navigator?.devices, own, t) : null;
  });
  const go = (event?: { metaKey: boolean; ctrlKey: boolean }) => { if (!disabled) actions.openSidebarRow(child.pane_id, { tab: Boolean(event?.metaKey || event?.ctrlKey) }); };
  const beside = useBesideDesk(child.pane_id);
  const record = session ? () => actions.openSessionRecord(session, { pane: child.pane_id }) : null;
  const toggle = () => actions.toggleSessionTree(child.pane_id);
  const menu = useTaskMenu(child, record, go, false, disabled, actions, false);
  const quiet = !child.state.title_emphasized && !(selected && child.state.selection_emphasizes_title);
  return (
    <li className={cn("group/task group/turn flex min-w-0 items-stretch rounded-xs pr-xs", !disabled && "cursor-pointer", selected ? "bg-selected" : "hover:bg-accent focus-within:bg-accent", rowDimmed(child) && "opacity-(--opacity-dimmed)")}
      data-task-child={child.pane_id} data-motion-key={motionKey("child", child.pane_id)} data-depth={depth} data-selected={selected ? "true" : undefined} onClick={go}>
      <TreeRails place={place} />
      <TreeChevron name={child.identity_label} open={open} onToggle={toggle} hangs chain={place.chain} disabled={disabled} data-task-chevron={child.pane_id} />
      <div className="flex min-w-0 flex-1 flex-col gap-xs py-xs pl-xs">
        <div className="flex min-h-(--size-sidebar-line) min-w-0 items-center gap-xs">
          <button type="button" data-task-focus="row" disabled={disabled} aria-current={selected || beside ? "true" : undefined} data-desk-beside={beside ? "true" : undefined} aria-expanded={open ?? undefined}
            aria-label={[child.identity_label, forkLabel(t, child), agentWithProfile(t, child), recordWords(t, child), child.record_summary, markWords(t, child), child.state.branch_badge, device].filter(Boolean).join(", ")}
            title={[beside ? t("desk.room.besideHint") : null, child.identity_label, agentWithProfile(t, child), recordWords(t, child), child.record_summary, markWords(t, child), rowSentence(t, child)].filter(Boolean).join("\n")}
            onClick={(event) => { event.stopPropagation(); go(event); }}
            onKeyDown={(event) => rowKey(event, open, toggle, record)}
            className="flex min-w-0 flex-1 items-center gap-xs text-left outline-none focus-visible:ring-1 focus-visible:ring-ring disabled:opacity-50">
            <StatusMark mark={child.mark} human={child.human_turn !== undefined} className={markTone(child)} /><AgentRowMark kind={child.agent_kind} profile={child.profile} />
            <AgentRecordTitle agent={child} className={cn("text-caption", quiet ? "text-subtle-foreground" : "text-foreground")} />
            <AgentForkMark agent={child} />
          </button>
          {device ? <span className="flex shrink-0 items-center gap-xxs rounded-xs border border-border px-xxs text-micro text-muted-foreground" data-task-device={device}><ServerIcon aria-hidden="true" className="size-(--size-icon-sm)" />{device}</span> : null}
          <AgentPrMark agent={child} pulls={rowPulls(child)} disabled={disabled} onOpen={(pull) => actions.openSessionPullRequest({ workspace_id: workspace, url: pull.url, number: pull.number, reference: pull.reference }, { pane: child.pane_id })} onExternal={(pull) => actions.openLink(pull.url, true)} />
          <TimeSlot agent={child} record={record} menu={menu} />
        </div>
        <ChildLine child={child} actions={actions} />
        {child.state.branch_badge ? <BranchLine agent={child} branch={child.state.branch_badge} /> : null}
      </div>
    </li>
  );
}

function ChildLine({ child, actions }: { child: AgentRow; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const indent = detailIndent(useAgentLogosShown() || Boolean(child.profile));
  // A declaring child says its person's turn and keeps Done in the tree too (PRD ask-human B14, B17).
  if (child.human_turn) {
    return <>
      <div className={cn(indent, "flex min-w-0 text-micro")} data-task-line="human_turn"><HumanTurnLine turn={child.human_turn} copy={actions.copyText} className="min-w-0 flex-1 text-micro" /></div>
      <HumanTurnDone turn={child.human_turn} actions={actions} className={indent} />
    </>;
  }
  const ask = child.state.session.group === "needs_you" ? child.state.ask : null;
  const parts: LineParts | null = ask ? askParts(t, ask) : agentLineParts(t, child);
  const look = child.look ?? undefined;
  if (!parts && !look) return null;
  return <>
    {parts ? <div className={cn(indent, "flex min-w-0 text-micro", ask ? "text-warning" : "text-subtle-foreground")} data-task-line={ask ? "ask" : "label"}><RowLineText parts={parts} className="min-w-0 flex-1" title={partsTitle(parts)} /></div> : null}
    {look ? <div className={cn(indent, "flex min-w-0")}><LookChip look={look} onOpen={() => actions.openLook(child.pane_id, look)} /></div> : null}
  </>;
}

/** Past five siblings, the rest wait behind one line at their depth (B10). */
function TreeMoreRow({ line, onShowAll }: { line: Extract<SidebarTreeLine, { kind: "more" }>; onShowAll: (parent: string) => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <li className="flex min-w-0 items-stretch rounded-xs pr-xs hover:bg-accent" data-motion-key={motionKey("more", line.parent)}>
      <TreeRails place={line.place} />
      <TreeChevron name="" open={null} hangs chain={line.place.chain} />
      <Button variant="text" size="inline" data-task-focus="tree-more" data-tree-more={line.count} onClick={() => onShowAll(line.parent)}
        className="min-w-0 flex-1 justify-start py-xs pl-xs text-micro">
        <span className="min-w-0 truncate">{t("agentSessions.tree.more", { count: line.count })}</span>
      </Button>
    </li>
  );
}

const DETAIL_INDENT = "pl-[calc(var(--size-agent-mark)+var(--spacing-xs))]";
/** A row that draws a mark before its title (the logo, or an automation's, a Hide AI's, a bot's or a profile's own mark while logos are hidden) indents its detail lines past it too. */
const DETAIL_INDENT_MARKED = "pl-[calc(var(--size-agent-mark)+var(--size-agent-badge-compact)+2*var(--spacing-xs))]";

function detailIndent(marked: boolean): string {
  return marked ? DETAIL_INDENT_MARKED : DETAIL_INDENT;
}

function BranchLine({ agent, branch }: { agent: AgentRow; branch: string }) {
  const path = useShellStore((state) => checkoutPathOfPane(state.rest, agent.pane_id));
  return (
    <div className={cn(detailIndent(useAgentLogosShown() || Boolean(agent.profile)), "flex min-w-0 items-center gap-xs text-micro text-muted-foreground")}>
      <GitBranchIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" />
      <span className="min-w-0 truncate font-mono" data-task-branch={agent.pane_id} title={[branch, path].filter(Boolean).join("\n")}>{branch}</span>
    </div>
  );
}

/** Right opens a row's children and Left folds them; Space opens its record (B12). */
function rowKey(event: KeyboardEvent<HTMLElement>, open: boolean | null, toggle: () => void, record: (() => void) | null) {
  if (event.metaKey || event.ctrlKey || event.altKey) return;
  if (event.key === " " && record) {
    event.preventDefault();
    return record();
  }
  if (open === null) return;
  if ((event.key === "ArrowRight" && !open) || (event.key === "ArrowLeft" && open)) {
    event.preventDefault();
    toggle();
  }
}

/** Up and Down move through the list's group folds and rows, Home and End to its ends (B12). */
function moveFocus(event: KeyboardEvent<HTMLElement>) {
  if (event.metaKey || event.ctrlKey || event.altKey) return;
  const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : null;
  if (step === null && event.key !== "Home" && event.key !== "End") return;
  const items = [...event.currentTarget.querySelectorAll<HTMLElement>("[data-task-focus]:not(:disabled)")];
  const current = (event.target as HTMLElement).closest<HTMLElement>("[data-task-focus]");
  const index = current ? items.indexOf(current) : -1;
  const next = event.key === "Home" ? items[0] : event.key === "End" ? items.at(-1) : items[Math.max(0, Math.min(items.length - 1, index + (step ?? 0)))];
  if (next) { event.preventDefault(); next.focus(); }
}
