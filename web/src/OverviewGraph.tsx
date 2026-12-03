import { isOnce } from "./automationWords";
import { MarkerType, ReactFlow, ReactFlowProvider, useReactFlow, useNodesInitialized, type Edge, type Node, type NodeTypes, type EdgeTypes } from "@xyflow/react";
import { EyeIcon, EyeOffIcon, MaximizeIcon, MinusIcon, PlusIcon, XIcon, LocateFixedIcon, RotateCcwIcon } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { Actions } from "./actions";
import { HumanTurnDone, HumanTurnLine } from "./components/human-turn";
import { ToolLed } from "./components/tool-mark";
import { AgentMark } from "./AgentMark";
import { agentWithProfile, markWords, rowAccessibleName } from "./agentRow";
import { AgentRecordTitle } from "./components/agent-record-title";
import { askWhat } from "./components/agent-tree";
import { RevisitStar, starred } from "./components/revisit-mark";
import { KindIcon } from "./components/kind-mark";
import { MissionAskChoices, MissionAskLine, useMissionAsks, useMissionPlace } from "./components/sidebar-mission-row";
import { LookLine } from "./automationMarks";
import { AutomationAskChoices, AutomationAskLine, AutomationLookAnswer, useAutomationAsks, useAutomationLooks } from "./components/sidebar-automation-row";
import { AutomationMark } from "./components/automation-mark";
import { automationOwnAsks, deskOwnAsks, missionOwnAsks, ownAskKey, standOwnAsks, type AutomationAsk, type AutomationLook, type DeskAsk, type OwnAsk } from "./ownAsks";
import { AskFace, useAskBot, useDeskAsks } from "./components/sidebar-desk-ask-row";
import { missionAskWhat, type MissionAsk } from "./missions";
import { Button } from "./components/ui/button";
import { ToggleGroup, ToggleGroupItem } from "./components/ui/toggle-group";
import { Kbd } from "./components/ui/kbd";
import { EmptyWelcome } from "./components/empty-welcome";
import { commandLabel } from "./shortcutLabels";
import { useEscapeLayer, useReturnFocus } from "./components/ui/layer";
import { between, cloud, communicationLines, exchangeLines, lineageLines, projectAccent, teamOutline, turnLines, type Area, type Orb } from "./overviewGraphLines";
import { Hint } from "./components/ui/tooltip";
import { StatusMark } from "./components/status-mark";
import { useInterfaceTranslation } from "./i18n/client";
import type { ToolCell } from "./agentScope";
import { frontDeviceId } from "./devices";
import { Input } from "./components/ui/input";
import { LAYOUT_NODE_LIMIT } from "./dependencyLayout";
import { ADD_PROJECT, checkoutChip, GRAPH_CHOICES_DEFAULTS, graphProjectIdOf, graphProjectKey, graphSessionId, graphSessionIdOf, graphSessionKey, graphSessionMatches, overviewGraphModel, overviewGraphTeam, sameGraphScope, type Communication, type GraphAgent, type GraphFocus, type OverviewGraphModel, type ProjectSummary } from "./overviewGraphModel";
import { projectDropPlaces, useGraphTheme, useOverviewGraphLayout, type RememberedPlaces } from "./overviewGraphLayout";
import { AddProjectGraphNode, ClusterGraphNode, GlowGraphNode, GraphLine, GraphStateCounts, hasGraphLine, launchWords, LineGraphEdge, OperatorGraphNode, ProjectGraphNode, SessionGraphNode, StartSlotGraphNode, TeamGraphNode, type AddProjectNode, type ClusterNode, type ExchangeBadge, type GlowNode, type LineEdge, type OperatorNode, type ProjectNode, type SessionNode, type StartSlotNode, type TeamNode } from "./overviewGraphNodes";
import type { BoardProject } from "./projectBoard";
import { sessionOfAgent } from "./sessionWork";
import type { GraphScope, OverviewGraphChoices, WorkSession } from "./snapshot";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";
import "@xyflow/react/dist/base.css";
import "./overviewGraph.css";
import { composingKey } from "./keys";

/** `tool`: the external tool whose cell the map draws; its centre is then the tool, not the operator. */
type Props = { projects: BoardProject[]; deviceId: string; tool?: ToolCell | null; actions: Actions; onOpenRecord?: (session: WorkSession) => void };
const NODE_TYPES: NodeTypes = { operator: OperatorGraphNode, project: ProjectGraphNode, glow: GlowGraphNode, cluster: ClusterGraphNode, team: TeamGraphNode, session: SessionGraphNode, start: StartSlotGraphNode, addProject: AddProjectGraphNode };
const EDGE_TYPES: EdgeTypes = { line: LineGraphEdge };
const PAGE_SIZE = 50;
/** The side column lists this many found sessions; more words narrow the rest. */
const FOUND_LIMIT = 20;
const OPERATOR = "operator";
/** Below this zoom the whole map is unreadable, so the first camera frames the current session instead. */
const READABLE_ZOOM = 0.5;

/** Production Overview owns the graph; the Factory continues to own its separate worker. */
export function OverviewGraph(props: Props) {
  const projectId = useUiStore((state) => state.overview.projectId);
  const [scopedSelection, setScopedSelection] = useState<{ deviceId: string; projectId: string; sessionId: string; shown: boolean } | null>(null);
  const revealProjectSession = useCallback((row: GraphAgent, shown = false) => {
    setScopedSelection({ deviceId: props.deviceId, projectId: row.project.id, sessionId: row.id, shown });
    useUiStore.getState().setOverview({ projectId: row.project.id });
  }, [props.deviceId]);
  const initial = scopedSelection?.deviceId === props.deviceId && scopedSelection.projectId === projectId ? scopedSelection : null;
  useEffect(() => { if (initial) setScopedSelection(null); }, [initial]);
  return <ReactFlowProvider key={`${props.tool?.connection ?? props.deviceId}:${projectId ?? "all"}`}><WorkGraph {...props} projectId={projectId} initialSelection={initial?.sessionId ?? null} initialShown={initial?.shown ?? false} revealProjectSession={revealProjectSession} /></ReactFlowProvider>;
}

/** `initialShown`: the initial selection is a pane's `개요에서 보기`, unfolded and framed like one taken on this map. */
type GraphProps = Props & { projectId: string | null; initialSelection: string | null; initialShown: boolean; revealProjectSession: (row: GraphAgent, shown?: boolean) => void };

/** The filter, the hidden and folded projects, the hand team folds and the dropped places are the core's (PRD overview-graph-remembered D-05): every change is one event and the view draws what the snapshot says. */
function WorkGraph({ projects, deviceId, tool = null, actions, onOpenRecord, projectId, initialSelection, initialShown, revealProjectSession }: GraphProps) {
  const { t } = useInterfaceTranslation();
  const rest = useShellStore((state) => state.rest);
  const choices: OverviewGraphChoices = rest?.ui_state?.overview_graph ?? GRAPH_CHOICES_DEFAULTS;
  const focus: GraphFocus = choices.focus;
  const includeResting = choices.include_resting;
  const hiddenProjects = useMemo<ReadonlySet<string>>(() => new Set(choices.hidden_projects.map(graphProjectIdOf)), [choices.hidden_projects]);
  const foldedProjects = useMemo<ReadonlySet<string>>(() => new Set(choices.folded_projects.map(graphProjectIdOf)), [choices.folded_projects]);
  // A team's fold the operator chose; a team nobody chose for opens folded when every descendant sleeps.
  const teamFolds = useMemo<ReadonlyMap<string, boolean>>(() => new Map(choices.team_folds.map((fold) => [graphSessionIdOf(fold.session), fold.folded])), [choices.team_folds]);
  const scopedDevice = projectId ? projects.find((project) => project.workspace.id === projectId)?.workspace.device_id ?? deviceId : deviceId;
  // A tool's map keeps its own places, so a drag there never moves the device's map (PRD hide-external-control B40).
  const toolId = tool?.connection ?? null;
  const scope = useMemo<GraphScope>(() => {
    const own = toolId ? { tool: toolId } : {};
    return projectId ? { kind: "project", device_id: scopedDevice, workspace_id: projectId, ...own } : { kind: "all", device_id: deviceId, ...own };
  }, [projectId, scopedDevice, deviceId, toolId]);
  const remembered = useMemo<RememberedPlaces>(() => ({
    anchors: new Map(choices.project_places.filter((place) => sameGraphScope(place.scope, scope)).map((place) => [graphProjectIdOf(place.key), { x: place.x, y: place.y }])),
    pins: new Map(choices.session_places.filter((place) => sameGraphScope(place.scope, scope)).map((place) => [graphSessionIdOf(place.key), { x: place.x, y: place.y }])),
  }), [choices.project_places, choices.session_places, scope]);
  const setFocus = (value: GraphFocus) => actions.changeOverviewGraph({ kind: "focus", focus: value });
  const setIncludeResting = (value: boolean) => actions.changeOverviewGraph({ kind: "focus", include_resting: value });
  // Freeze the core-confirmed entry identity, including native session and graph digest.
  // A later pane reuse cannot become the entry selection.
  const [entry] = useState(() => {
    const store = useShellStore.getState();
    const pane = store.focusedPaneId;
    if (!pane || !store.rest || frontDeviceId(store.rest) !== deviceId) return null;
    const row = projects.flatMap((project) => project.agents).find((row) => row.pane_id === pane && row.device_id === deviceId);
    const proof = store.rest.overview_graph?.sessions.find((row) => row.pane_id === pane && row.device_id === deviceId);
    return row?.session_id && proof ? { id: graphSessionId(deviceId, pane, proof.session_digest), native: row.session_id } : null;
  });
  const [highlightedSession, setHighlightedSession] = useState<string | null>(initialSelection ?? entry?.id ?? null);
  const [query, setQuery] = useState("");
  const [mode, setMode] = useState<"graph" | "list">("graph");
  const [selection, setSelection] = useState<string | null>(initialSelection);
  const [hovered, setHovered] = useState<string | null>(null);
  const [focused, setFocused] = useState<string | null>(null);
  // Each drag step redraws from the live map.
  const [, setMoved] = useState(0);
  const [pointedProject, setPointedProject] = useState<string | null>(null);
  const projectDrag = useRef<{ project: string; from: { x: number; y: number }; anchor: { x: number; y: number } } | null>(null);
  const [retry, setRetry] = useState(0);
  const host = useRef<HTMLDivElement>(null);
  const opener = useRef<HTMLElement | null>(null);
  const theme = useGraphTheme();
  const model = useMemo(() => overviewGraphModel(projects, rest?.overview_graph, projectId, { focus, includeResting, pinned: entry ? [entry.id] : [], selected: highlightedSession, chosen: selection, tool: tool !== null }), [projects, rest?.overview_graph, projectId, focus, includeResting, entry, highlightedSession, selection, tool]);
  // In an external tool's cell the map starts nothing: what the operator starts is never the tool's work (PRD hide-external-control B40).
  const starts = tool === null;
  const layout = useOverviewGraphLayout(model, host, retry, remembered, starts);
  const flow = useReactFlow();
  const { fitView, zoomIn, zoomOut } = flow;
  const nodesInitialized = useNodesInitialized();
  const cameraInitialized = useRef(false);
  // The session a pane's 개요에서 보기 chose, until the camera has framed it.
  const framing = useRef<string | null>(initialShown ? initialSelection : null);
  const current = model.allAgents.find((row) => row.id === entry?.id && row.agent.session_id === entry.native);
  const shownProject = (id: string) => !hiddenProjects.has(id);
  const centerOn = useCallback((ids: readonly string[]) => { if (ids.length) void fitView({ nodes: ids.map((id) => ({ id })), padding: 0.2, maxZoom: 1, duration: 0 }); }, [fitView]);
  const centerProject = useCallback((id: string) => centerOn(model.visible.filter((row) => row.projectId === id).map((row) => row.id)), [centerOn, model.visible]);
  // The whole map, with the operator at the center of the view rather than the middle of the map's bounds.
  const operatorZoom = useCallback(() => {
    const canvas = host.current?.querySelector(".og-canvas")?.getBoundingClientRect();
    // A glow reaches past its sessions and is not part of what must fit.
    const bounds = flow.getNodesBounds(flow.getNodes().filter((node) => node.type !== "glow"));
    const across = Math.max(-bounds.x, bounds.x + bounds.width);
    const down = Math.max(-bounds.y, bounds.y + bounds.height);
    return canvas && across > 0 && down > 0 ? Math.min(1, Math.min(canvas.width / (2 * across), canvas.height / (2 * down)) / 1.16) : 1;
  }, [flow]);
  const fitOperator = useCallback(() => void flow.setCenter(0, 0, { zoom: operatorZoom(), duration: 0 }), [flow, operatorZoom]);
  const restoreCamera = useCallback(() => {
    const zoom = operatorZoom();
    if (zoom >= READABLE_ZOOM || !layout.size) { fitOperator(); return; }
    // A map too large to read whole starts at the current session, or the operator.
    const node = current ? flow.getInternalNode(current.id) : undefined;
    const point = node ? { x: node.internals.positionAbsolute.x + (node.measured.width ?? 0) / 2, y: node.internals.positionAbsolute.y + (node.measured.height ?? 0) / 2 } : { x: 0, y: 0 };
    void flow.setCenter(point.x, point.y, { zoom: 0.8, duration: 0 });
  }, [current, layout.size, fitOperator, operatorZoom, flow]);
  useEffect(() => {
    if (!nodesInitialized || layout.phase !== "ready" || cameraInitialized.current) return;
    cameraInitialized.current = true;
    restoreCamera();
  }, [nodesInitialized, layout.phase, restoreCamera]);
  const rememberOpener = useCallback((target?: HTMLElement) => {
    const active = target ?? document.activeElement;
    if (active instanceof HTMLElement && active !== document.body && !active.closest(".og-details")) opener.current = active;
  }, []);
  const highlight = useCallback((id: string | null, keyboard: boolean) => { if (keyboard) setFocused(id); else setHovered(id); }, []);
  const teamFolded = useCallback((root: string) => teamFolds.get(root) ?? model.quietBranches.has(root), [teamFolds, model.quietBranches]);
  const sessionKeyOf = useCallback((id: string) => { const row = model.allAgents.find((row) => row.id === id); return row ? graphSessionKey(row) : undefined; }, [model.allAgents]);
  const projectKeyOf = useCallback((id: string) => { const summary = model.summaries.find((summary) => summary.id === id); return summary ? graphProjectKey(summary.project.workspace) : undefined; }, [model.summaries]);
  const toggleTeam = useCallback((root: string) => { const session = sessionKeyOf(root); if (session) actions.changeOverviewGraph({ kind: "team_folded", session, folded: !teamFolded(root) }); }, [actions, sessionKeyOf, teamFolded]);
  // A project's `+` opens the start panel on it; the start keeps the Overview in front, where the new session joins the map.
  const startInProject = useCallback((workspaceId: string) => actions.openStartPanel(workspaceId, { stay: true }), [actions]);
  // The operator's own `+` names no project: the panel picks its target as ⌘K's Start an agent does.
  const startAnywhere = useCallback(() => actions.openStartPanel(undefined, { stay: true }), [actions]);
  const toggleFoldProject = useCallback((id: string) => { const project = projectKeyOf(id); if (project) actions.changeOverviewGraph({ kind: "project_folded", project, folded: !foldedProjects.has(id) }); }, [actions, projectKeyOf, foldedProjects]);
  const foldAll = () => actions.changeOverviewGraph({ kind: "fold_all", projects: model.projects.map((group) => graphProjectKey(group.project.workspace)) });
  const revealing = useRef<string | null>(null);
  useEffect(() => { if (revealing.current && !hiddenProjects.has(revealing.current)) revealing.current = null; }, [hiddenProjects]);
  const hiddenNow = useCallback((project: string) => hiddenProjects.has(project) && revealing.current !== project, [hiddenProjects]);
  const chooseSession = useCallback((id: string, target?: HTMLElement) => {
    const row = model.allAgents.find((row) => row.id === id);
    // A session outside the graph budget has a deterministic route back to a graph.
    // Scope navigation is explicit user selection and does not move the existing map.
    if (row && !model.projects.some((group) => group.id === row.projectId)) { revealProjectSession(row); return; }
    if (row && hiddenProjects.has(row.projectId)) {
      // The core shows the project again on its next answer; until then its chosen session stays chosen.
      revealing.current = row.projectId;
      actions.changeOverviewGraph({ kind: "project_hidden", project: graphProjectKey(row.project), hidden: false });
    }
    rememberOpener(target); framing.current = null; setHighlightedSession(id); setSelection(id);
  }, [rememberOpener, model.allAgents, model.projects, revealProjectSession, hiddenProjects, actions]);
  // A pane's 개요에서 보기 (PRD pane-open-in-overview D-02, D-05, D-06): the session is chosen
  // with no opener, so Escape closes its details and leaves the keyboard on the Overview,
  // and what hides it - its project hidden or folded, its team folded - opens. Each of those
  // is read from the map as it is drawn with this session chosen, since a choice draws a
  // session the filter leaves out and can make its team a quiet one. The budget is the map's
  // as it stands: choosing does not buy a project its admission (B9).
  const showSession = useCallback((row: GraphAgent, scoped: boolean, target?: HTMLElement) => {
    const drawn = overviewGraphModel(projects, rest?.overview_graph, projectId, { focus, includeResting, pinned: entry ? [entry.id] : [], selected: highlightedSession, chosen: row.id, tool: tool !== null });
    if (!scoped && !drawn.projects.some((group) => group.id === row.projectId)) { revealProjectSession(row, true); return; }
    if (hiddenProjects.has(row.projectId)) {
      revealing.current = row.projectId;
      actions.changeOverviewGraph({ kind: "project_hidden", project: graphProjectKey(row.project), hidden: false });
    }
    if (foldedProjects.has(row.projectId)) actions.changeOverviewGraph({ kind: "project_folded", project: graphProjectKey(row.project), folded: false });
    const root = teamRootOf(row.id, drawn.layoutParents);
    const team = drawn.allAgents.find((one) => one.id === root);
    if (root !== row.id && team && (teamFolds.get(root) ?? drawn.quietBranches.has(root))) actions.changeOverviewGraph({ kind: "team_folded", session: graphSessionKey(team), folded: false });
    if (target) rememberOpener(target); else opener.current = null;
    framing.current = row.id;
    setHighlightedSession(row.id);
    setSelection(row.id);
  }, [projects, rest?.overview_graph, projectId, focus, includeResting, entry, highlightedSession, revealProjectSession, hiddenProjects, foldedProjects, teamFolds, actions, rememberOpener]);
  // A session found by the side column's search is shown as a pane's 개요에서 보기 shows it, with the search to return to.
  const showFound = useCallback((id: string, target: HTMLElement) => { const row = model.allAgents.find((row) => row.id === id); if (row) showSession(row, false, target); }, [model.allAgents, showSession]);
  const reveal = useUiStore((state) => state.overviewReveal);
  useEffect(() => {
    // Read from the store, so a second run of the effect never takes the same press twice.
    const pending = useUiStore.getState().overviewReveal;
    if (!reveal || !pending || pending.deviceId !== deviceId) return;
    useUiStore.setState({ overviewReveal: null });
    // The core's graph proof names the session, as the entry highlight's does, so the choice keeps its id.
    const row = model.allAgents.find((row) => row.deviceId === pending.deviceId && row.agent.pane_id === pending.paneId && row.agent.session_id === pending.sessionId && row.digest !== null);
    // The map does not know the session yet: Work opens with nothing chosen (B10).
    if (!row) { useShellStore.getState().noteDiagnostic(`overview: device ${pending.deviceId} pane ${pending.paneId} session ${pending.sessionId} is not on the map yet`); return; }
    showSession(row, false);
  }, [reveal, deviceId, model.allAgents, showSession]);
  const shownInitially = useRef(false);
  useEffect(() => {
    if (shownInitially.current || !initialShown || !initialSelection) return;
    const row = model.allAgents.find((row) => row.id === initialSelection);
    if (!row) return;
    shownInitially.current = true;
    showSession(row, true);
  }, [initialShown, initialSelection, model.allAgents, showSession]);
  const returnFocus = useReturnFocus(selection !== null, { target: () => opener.current, within: () => host.current?.querySelector<HTMLElement>(".og-details") ?? null });
  const close = useCallback(() => {
    returnFocus(new Event("closeAutoFocus", { cancelable: true }));
    // A show-again the core never answered stops holding the choice open once it closes.
    revealing.current = null;
    // Every way a choice ends comes through here, and it takes back the camera it asked for.
    framing.current = null;
    setSelection(null);
  }, [returnFocus]);
  useEscapeLayer(selection !== null, close);
  // A resting team member is chosen from the team list even while it is not drawn.
  const agent = selection ? model.allAgents.find((row) => row.id === selection) : undefined;
  useEffect(() => { if (selection && (!agent || hiddenNow(agent.projectId))) close(); }, [selection, agent, hiddenNow, close]);
  useEffect(() => {
    const row = model.allAgents.find((row) => row.id === highlightedSession);
    if (highlightedSession && (!row || highlightedSession === entry?.id && !current || row && hiddenNow(row.projectId))) setHighlightedSession(null);
  }, [highlightedSession, model.agents, model.allAgents, entry?.id, current, hiddenNow]);
  const toggleProject = useCallback((id: string) => { const project = projectKeyOf(id); if (project) actions.changeOverviewGraph({ kind: "project_hidden", project, hidden: !hiddenProjects.has(id) }); }, [actions, projectKeyOf, hiddenProjects]);
  const openRecord = onOpenRecord ?? actions.openSessionRecord;
  const activeSession = selection ?? highlightedSession;
  const size = layout.size;
  const map = layout.map;
  // Positions come from the live map, so a drag step shows at once.
  const points = map?.positions() ?? layout.points;
  const nodes: Node[] = [];
  const orbs = new Map<string, Orb>();
  const projectsById = new Map(model.projects.map((group) => [group.id, group]));
  const agentsById = new Map(model.allAgents.map((row) => [row.id, row]));
  const pointOf = (id: string) => points.get(id) ?? points.get(projectsById.get(agentsById.get(id)?.projectId ?? "")?.revealSlot ?? "");
  const teamOf = (id: string) => pointOf(id)?.team ?? id;
  // A chosen session is framed at a readable size once the map has placed it (B5).
  const framePoint = framing.current ? pointOf(framing.current) : undefined;
  useEffect(() => {
    if (!framePoint || !nodesInitialized || layout.phase !== "ready") return;
    framing.current = null;
    cameraInitialized.current = true;
    void flow.setCenter(framePoint.x, framePoint.y, { zoom: 1, duration: 0 });
  }, [framePoint, nodesInitialized, layout.phase, flow]);
  const chosenTeam = selection ? teamOf(selection) : null;
  const lineageTeam = selection ? model.teams.get(selection) ?? selection : null;
  const counterparts = new Set(model.communication.flatMap((pair) => pair.source === selection ? [pair.target] : pair.target === selection ? [pair.source] : []));
  const pointed = hovered ?? focused;
  const pointedRelated = new Set(pointed ? [pointed, ...model.communication.flatMap((pair) => pair.source === pointed ? [pair.target] : pair.target === pointed ? [pair.source] : [])] : []);
  const summariesById = new Map(model.summaries.map((summary) => [summary.id, summary]));
  // While the side column's search has words, what it finds stays bright and the rest dims; a chosen session's panel replaces the search, and its own dimming with it.
  const needle = query.trim().toLocaleLowerCase();
  const found = selection === null && needle ? new Set(model.allAgents.filter((row) => graphSessionMatches(row, needle) || row.project.label.toLocaleLowerCase().includes(needle)).map((row) => row.id)) : null;
  const missed = (rows: readonly GraphAgent[]) => found !== null && !rows.some((row) => found.has(row.id));
  // What each placed session is drawn as: itself, its folded team's root, or its folded project's circle.
  const endpoint = new Map<string, string>();
  const drawnRoots = new Set<string>();
  const clusterProject = new Map<string, string>();
  const cluster = (id: string) => `cluster:${id}`;
  const visibleByProject = new Map<string, GraphAgent[]>();
  for (const row of model.visible) visibleByProject.set(row.projectId, [...(visibleByProject.get(row.projectId) ?? []), row]);
  if (size && layout.phase === "ready") {
    nodes.push({ id: OPERATOR, type: "operator", position: { x: -size.operator / 2, y: -size.operator / 2 }, width: size.operator, height: size.operator, measured: { width: size.operator, height: size.operator }, data: tool ? { label: `${tool.name} · ${t("devices.rail.tool")}`, glyph: tool.name, tool: tool.connection, startLabel: t("overviewGraph.newAgent"), start: null } : { label: t("overviewGraph.operator"), glyph: t("overviewGraph.operator"), tool: null, startLabel: t("overviewGraph.newAgent"), start: startAnywhere }, draggable: false, connectable: false, focusable: false, selectable: false, style: { pointerEvents: "none" }, zIndex: 3 } satisfies OperatorNode);
    orbs.set(OPERATOR, { x: 0, y: 0, r: size.operator / 2 });
    // A project stands out while its name or row is pointed at, or one of its sessions is chosen and its
    // details are open (PRD D-17); the current pane's highlight at entry is not a choice and lights nothing.
    const chosenProject = selection ? agentsById.get(selection)?.projectId : undefined;
    const emphasizedProject = (id: string) => pointedProject === id || chosenProject === id;
    const sessions: SessionNode[] = [];
    for (const group of model.projects) {
      if (!shownProject(group.id)) continue;
      const members = (visibleByProject.get(group.id) ?? []).filter((row) => pointOf(row.id));
      if (!members.length) continue;
      const accent = projectAccent(group.id);
      const middle = cloud([...members.map((row) => pointOf(row.id)!), ...(!foldedProjects.has(group.id) && points.get(group.startSlot) ? [points.get(group.startSlot)!] : [])], size.root.width / 2);
      // Folded or not, the project keeps its glow, so its circle reads as the same project (PRD D-19).
      const glow = middle.r * 2;
      nodes.push({ id: `glow:${group.id}`, type: "glow", position: { x: middle.x - middle.r, y: middle.y - middle.r }, width: glow, height: glow, measured: { width: glow, height: glow }, data: { accent, emphasized: emphasizedProject(group.id) }, draggable: false, connectable: false, focusable: false, selectable: false, style: { pointerEvents: "none" }, zIndex: 0 } satisfies GlowNode);
      if (foldedProjects.has(group.id)) {
        // A folded project keeps its place as one circle where its sessions were.
        const summary = summariesById.get(group.id);
        if (!summary) continue;
        const orb = size.root.orb * 1.5;
        const box = { width: size.label.width, height: orb + size.gap * 7 };
        nodes.push({ id: cluster(group.id), type: "cluster", position: { x: middle.x - box.width / 2, y: middle.y - orb / 2 }, ...box, measured: box, data: { summary, accent, orb, emphasized: emphasizedProject(group.id), muted: missed(members), unfold: toggleFoldProject, point: setPointedProject, start: starts ? startInProject : null }, dragHandle: ".og-cluster-drag", draggable: true, connectable: false, focusable: false, selectable: false, zIndex: 2 } satisfies ClusterNode);
        orbs.set(cluster(group.id), { x: middle.x, y: middle.y, r: orb / 2 });
        for (const row of members) endpoint.set(row.id, cluster(group.id));
        clusterProject.set(cluster(group.id), group.id);
        continue;
      }
      // The start circle stands among the sessions, so the name and the glow take it in.
      const slot = points.get(group.startSlot);
      const top = Math.min(...members.map((row) => pointOf(row.id)!.y), ...(slot ? [slot.y] : [])) - size.root.orb / 2 - size.gap * 2 - size.label.height;
      if (slot) nodes.push({ id: group.startSlot, type: "start", position: { x: slot.x - size.root.orb / 2, y: slot.y - size.root.orb / 2 }, width: size.root.orb, height: size.root.orb, measured: { width: size.root.orb, height: size.root.orb }, data: { workspaceId: group.project.workspace.id, label: t("sidebar.startAgentIn", { name: group.project.workspace.label }), accent, muted: missed(members), start: startInProject }, draggable: false, connectable: false, focusable: false, selectable: false, zIndex: 2 } satisfies StartSlotNode);
      nodes.push({ id: group.id, type: "project", position: { x: middle.x - size.label.width / 2, y: top }, width: size.label.width, height: size.label.height, measured: size.label, data: { group, accent, current: current?.projectId === group.id, emphasized: emphasizedProject(group.id), muted: missed(members), fold: toggleFoldProject, point: setPointedProject }, dragHandle: ".og-project-drag", draggable: true, connectable: false, focusable: false, selectable: false, zIndex: 1 } satisfies ProjectNode);
      const drawnHere = new Set(members.map((row) => row.id));
      for (const row of members) {
        const point = pointOf(row.id)!;
        const root = point.team === row.id || row.id === group.revealed?.id;
        // A folded team's descendants are drawn as their root.
        if (!root && drawnHere.has(point.team) && teamFolded(point.team)) { endpoint.set(row.id, point.team); continue; }
        endpoint.set(row.id, row.id);
        if (root) drawnRoots.add(row.id);
        const shape = root ? size.root : size.child;
        orbs.set(row.id, { x: point.x, y: point.y, r: shape.orb / 2 });
        const descendants = root ? members.filter((member) => member.id !== row.id && pointOf(member.id)!.team === row.id) : [];
        const activity = descendants.map((member) => member.activity);
        const team = descendants.length ? { count: descendants.length, turn: activity.filter((value) => value === "turn").length, going: activity.filter((value) => value === "working").length, done: activity.filter((value) => value === "results").length, folded: teamFolded(row.id), toggle: () => toggleTeam(row.id) } : null;
        const related = selection === row.id || teamOf(row.id) === chosenTeam || model.teams.get(row.id) === lineageTeam || counterparts.has(row.id);
        // The layout owns these fixed dimensions. Retaining them also preserves React Flow's
        // measured handle bounds when hover/focus replaces a controlled node object.
        const measured = { width: shape.width, height: shape.height };
        sessions.push({ id: row.id, type: "session", position: { x: point.x - shape.width / 2, y: point.y - shape.orb / 2 }, ...measured, measured, selected: activeSession === row.id, data: { row, root, branch: checkoutChip(row, agentsById.get(model.parents.get(row.id) ?? "")), context: model.context.has(row.id), muted: selection !== null ? !related : missed(team?.folded ? [row, ...descendants] : [row]), highlighted: pointedRelated.has(row.id), current: current?.id === row.id, team, highlight, choose: chooseSession }, dragHandle: ".og-session-drag", draggable: true, connectable: false, focusable: false, selectable: false, zIndex: 2 });
      }
    }
    // The map's Add project place, where the physics left room for it.
    const adding = points.get(ADD_PROJECT.slot);
    if (adding) {
      const box = { width: size.root.width, height: size.root.orb };
      nodes.push({ id: ADD_PROJECT.slot, type: "addProject", position: { x: adding.x - box.width / 2, y: adding.y - box.height / 2 }, ...box, measured: box, data: { label: t("overviewGraph.addProject"), add: () => actions.openAddProject() }, draggable: false, connectable: false, focusable: false, selectable: false, zIndex: 2 } satisfies AddProjectNode);
    }
    // The chosen team's dashed outline goes round its circles and words.
    if (chosenTeam) {
      const members = sessions.filter((node) => teamOf(node.id) === chosenTeam).map((node): Area => ({ left: node.position.x, top: node.position.y, right: node.position.x + node.width!, bottom: node.position.y + node.height! }));
      if (members.length > 1) {
        const shape = teamOutline(members, size.gap / 2);
        nodes.push({ id: `team:${chosenTeam}`, type: "team", position: { x: shape.left, y: shape.top }, width: shape.width, height: shape.height, measured: { width: shape.width, height: shape.height }, data: { path: shape.path, width: shape.width, height: shape.height, selected: true }, draggable: false, connectable: false, focusable: false, selectable: false, style: { pointerEvents: "none" }, zIndex: 1 } satisfies TeamNode);
      }
    }
    nodes.push(...sessions);
  }
  const arrow = (color: string) => ({ type: MarkerType.ArrowClosed, color, width: 18, height: 18, orient: "auto-start-reverse" });
  const clearance = size ? size.gap / 3 : 0;
  const edges: Edge[] = [];
  const line = (id: string, from: string, to: string, className: string, extra: Partial<LineEdge> = {}, exchange?: ExchangeBadge) => {
    const a = orbs.get(from);
    const b = orbs.get(to);
    const ends = a && b ? between(a, b, clearance) : null;
    if (ends) edges.push({ id, source: from, target: to, sourceHandle: "source", targetHandle: "target", type: "line", className, data: { ...ends, exchange }, focusable: false, selectable: false, zIndex: 0, ...extra } satisfies LineEdge);
  };
  const lineState = { selection, lineageTeam, pointed, teams: model.teams };
  // Every drawn root, and every folded project, is tied faintly to the operator; one holding the
  // operator's turn, its own or a folded member's, points at it in amber instead, muted outside the chosen team.
  const tied = new Map<string, boolean>();
  for (const [id, at] of endpoint) {
    if (at === id && !drawnRoots.has(id)) continue;
    tied.set(at, (tied.get(at) ?? false) || agentsById.get(id)!.activity === "turn");
  }
  const turns = new Map(turnLines([...tied].map(([id, turn]) => ({ id, turn })), new Set(tied.keys()), lineState).map((turn) => [turn.id, turn.muted]));
  const selectedProject = selection ? agentsById.get(selection)?.projectId : undefined;
  for (const id of tied.keys()) {
    // A folded project's arrow stays bright while the chosen session is inside it.
    const project = clusterProject.get(id);
    const muted = project !== undefined && turns.has(id) ? selection !== null && selectedProject !== project : turns.get(id);
    if (muted === undefined) line(`mine:${id}`, OPERATOR, id, "og-mine");
    else line(`turn:${id}`, id, OPERATOR, `og-turn${muted ? " og-muted" : ""}`, { markerEnd: arrow("var(--warning)") });
  }
  for (const { parent, child, emphasized } of lineageLines(model.visible.filter((row) => endpoint.get(row.id) === row.id).map((row) => row.id), model.layoutParents, teamOf, chosenTeam)) {
    if (endpoint.get(parent) === parent) line(`lineage:${parent}:${child}`, parent, child, `og-lineage${emphasized ? " og-emphasized" : ""}`);
  }
  // A line touching the chosen or pointed session carries its counts; its hint says them per direction.
  const drawnName = (id: string) => agentsById.get(id)?.agent.identity_label ?? projectsById.get(clusterProject.get(id) ?? "")?.project.workspace.label ?? id;
  for (const { id, from, to, active, muted, badged, letters, directions } of exchangeLines(communicationLines(model.communication, (id) => endpoint.has(id), lineState), (id) => endpoint.get(id), lineState)) {
    const marker = arrow("var(--subtle-foreground)");
    const forward = directions.some((row) => row.from === from && row.to === to);
    const [start, end] = forward ? [from, to] : [to, from];
    const exchange = badged ? { letters, label: directions.map((row) => t("overviewGraph.exchangeLine", { from: drawnName(row.from), to: drawnName(row.to), counts: t("overviewGraph.letterCount", { count: row.letters }) })).join("\n") } : undefined;
    line(id, start, end, `og-communication${active ? " og-emphasized" : muted ? " og-muted" : ""}`, { markerEnd: marker, markerStart: directions.length > 1 ? marker : undefined }, exchange);
  }
  const positionOf = (id: string) => orbs.get(id) ?? { x: 0, y: 0 };
  // A session follows the hand through the physics; a project's name or folded circle carries every session of the project.
  const nodeById = new Map(nodes.map((node) => [node.id, node]));
  const projectOfHandle = (node: Node) => node.type === "project" ? node.id : node.type === "cluster" ? (node as ClusterNode).data.summary.id : null;
  const dragStart = (_: unknown, node: Node) => {
    if (node.type === "session") map?.grab(node.id);
    const project = projectOfHandle(node);
    const anchor = project ? map?.anchorOf(project) : undefined;
    projectDrag.current = project && anchor ? { project, from: { ...node.position }, anchor } : null;
  };
  const dragging = (_: unknown, node: Node) => {
    const shown = nodeById.get(node.id);
    if (!map || !shown) return;
    if (node.type === "session") map.drag(node.id, { x: node.position.x + (orbs.get(node.id)!.x - shown.position.x), y: node.position.y + (orbs.get(node.id)!.y - shown.position.y) });
    // The project follows the hand's whole travel since the grab, measured against the live map, so a
    // step that arrives before the last one was drawn is never counted twice.
    const held = projectDrag.current;
    const now = held ? map.anchorOf(held.project) : undefined;
    if (held && now) map.moveProject(held.project, { x: held.anchor.x + node.position.x - held.from.x - now.x, y: held.anchor.y + node.position.y - held.from.y - now.y });
    setMoved((value) => value + 1);
  };
  // A drop is one event: the session where it was put, or the project with the pinned sessions it carried (D-10).
  const unscaled = (point: { x: number; y: number }) => ({ x: point.x / layout.scale, y: point.y / layout.scale });
  const dragStop = (_: unknown, node: Node) => {
    if (node.type === "session") {
      map?.drop(node.id);
      const pin = map?.pinOf(node.id);
      const session = sessionKeyOf(node.id);
      if (pin && session) actions.changeOverviewGraph({ kind: "place", scope, projects: [], sessions: [{ key: session, ...unscaled(pin) }] });
    } else if (projectDrag.current) {
      const id = projectDrag.current.project;
      map?.dropProject(id);
      const dropped = map ? projectDropPlaces(map, id, remembered, layout.scale) : null;
      const project = projectKeyOf(id);
      const sessions = (dropped?.pins ?? []).flatMap(({ id: pinned, at }) => { const key = sessionKeyOf(pinned); return key ? [{ key, ...at }] : []; });
      if (dropped && project) actions.changeOverviewGraph({ kind: "place", scope, projects: [{ key: project, ...dropped.anchor }], sessions });
    }
    projectDrag.current = null;
    setMoved((value) => value + 1);
  };
  // Unfold all opens the map's projects and every team drawn under a root.
  const unfoldAll = () => actions.changeOverviewGraph({
    kind: "unfold_all",
    projects: model.projects.map((group) => graphProjectKey(group.project.workspace)),
    teams: [...new Set([...[...points].flatMap(([id, point]) => point.team !== id ? [point.team] : []), ...model.quietBranches.keys()])].flatMap((root) => { const key = sessionKeyOf(root); return key ? [key] : []; }),
  });
  const resetLayout = () => { layout.reset(); cameraInitialized.current = false; actions.changeOverviewGraph({ kind: "reset_places", scope }); };
  // With no session awake there is nothing to filter or arrange: the map gives its place to the one next step.
  const awake = model.allAgents.filter((row) => row.activity !== "resting").length;
  const inScope = projectId ? projects.filter((project) => project.workspace.id === projectId) : projects;
  const startsIn = inScope.length === 1 ? inScope[0] : undefined;
  const startChord = commandLabel("start_agent");
  const showEvery = () => actions.changeOverviewGraph({ kind: "focus", focus: "all", include_resting: true });
  const showList = mode === "list" || layout.phase === "failed" || !size;
  return <div className="overview-graph" ref={host} data-overview-graph="true" data-graph-phase={layout.phase} data-graph-tool={tool ? tool.connection : undefined}>
    {awake === 0 && model.agents.length === 0 ? (
      <EmptyWelcome pose="agents" title={t("overviewGraph.welcome")} detail={startsIn ? t("overviewGraph.welcomeWhere", { project: startsIn.workspace.label }) : undefined} data-graph-welcome="true">
        <span className="flex items-center gap-sm">
          {starts ? <Button onClick={() => actions.openStartPanel(startsIn?.workspace.id)} data-graph-welcome-action="start_agent">{t("overviewGraph.newAgent")}</Button> : null}
          {starts && startChord ? <Kbd aria-hidden="true">{startChord}</Kbd> : null}
        </span>
        {model.allAgents.length > 0 ? <Button variant="ghost" size="sm" onClick={showEvery} data-graph-welcome-action="show_resting">{t("overviewGraph.showResting", { count: model.allAgents.length })}</Button> : null}
      </EmptyWelcome>
    ) : <>
      <div className="og-toolbar">
        <div><h2>{t("overviewGraph.title")}</h2></div>
        <div className="og-toolbar-actions">{mode === "graph" ? <><Button variant="ghost" size="sm" onClick={foldAll}>{t("overviewGraph.foldAll")}</Button><Button variant="ghost" size="sm" onClick={unfoldAll}>{t("overviewGraph.unfoldAll")}</Button></> : null}{projectId ? <Button variant="ghost" size="sm" onClick={() => useUiStore.getState().setOverview({ projectId: null })}>{t("overviewGraph.allProjects")}</Button> : null}<ToggleGroup type="single" value={mode} onValueChange={(value) => { if (value === "graph" || value === "list") setMode(value); }} aria-label={t("overviewGraph.title")}><ToggleGroupItem value="graph">{t("overviewGraph.graph")}</ToggleGroupItem><ToggleGroupItem value="list">{t("overviewGraph.list")}</ToggleGroupItem></ToggleGroup></div>
      </div>
      <div className="og-filters">
        <div role="group" aria-label={t("overviewGraph.filter")}><span className="og-filter-scope">{t("overviewGraph.sessionScope")}</span>{(["all", "turn", "working", "results"] as const).map((value) => <Button key={value} variant={focus === value ? "secondary" : "ghost"} size="sm" aria-pressed={focus === value} data-focus={value} onClick={() => setFocus(value)}>{t(tool && value === "turn" ? "taskLens.tool.group.needs_you" : `overviewGraph.focus.${value}`)}{!tool && value === "turn" ? null : <> <span>{model.counts[value]}</span></>}</Button>)}</div>
        <label><input type="checkbox" checked={includeResting} onChange={(event) => setIncludeResting(event.target.checked)} />{t("overviewGraph.includeResting")}</label>
      </div>
      {model.limited ? <p className="og-notice" role="status">{t("overviewGraph.limit", { count: LAYOUT_NODE_LIMIT })}</p> : null}
      {model.agents.length > 0 && layout.phase === "loading" && mode === "graph" ? <p className="og-notice" role="status">{t("overviewGraph.loading")}</p> : null}
      {model.agents.length > 0 && layout.phase === "failed" && mode === "graph" ? <div className="og-notice" role="status"><span>{t("overviewGraph.failed")}</span><Button variant="outline" size="sm" onClick={() => setRetry((value) => value + 1)}>{t("overviewGraph.retry")}</Button></div> : null}
      {model.agents.length === 0 ? <div className="og-empty"><p>{t("overviewGraph.filteredEmpty")}</p><Button variant="outline" size="sm" onClick={showEvery}>{t("overviewGraph.resetFilters")}</Button>{starts ? <Button variant="outline" size="sm" onClick={() => actions.openStartPanel(projectId ?? undefined)} data-graph-empty-action="start_agent">{t("overviewGraph.newAgent")}</Button> : null}</div> : null}
    </>}
    {/* A mission no row carries waits on the operator with no session drawn too (PRD mission-node-simple B14). */}
    {model.agents.length === 0 ? <OverviewMissionAsks deviceId={scopedDevice} projectId={projectId} tool={tool} actions={actions} /> : null}
    {model.agents.length > 0 ? <div className="og-stage">
      <div className="og-canvas">{!showList ? <ReactFlow zIndexMode="manual" colorMode={theme} nodes={nodes} edges={edges} nodeTypes={NODE_TYPES} edgeTypes={EDGE_TYPES} nodesDraggable onNodeDragStart={dragStart} onNodeDrag={dragging} onNodeDragStop={dragStop} nodesConnectable={false} nodesFocusable={false} edgesFocusable={false} elementsSelectable={false} deleteKeyCode={null} selectionKeyCode={null} multiSelectionKeyCode={null} panOnDrag panOnScroll zoomOnScroll defaultViewport={{ x: 24, y: 24, zoom: 1 }} minZoom={0.05} maxZoom={2} onPaneClick={() => { close(); setHighlightedSession(null); }} ariaLabelConfig={{ "node.a11yDescription.default": t("overviewGraph.nodeHelp"), "node.a11yDescription.keyboardDisabled": t("overviewGraph.nodeHelp") }}>
        <div className="og-zoom nopan nodrag"><Hint label={t("overviewGraph.zoomOut")}><Button variant="ghost" size="icon-sm" onClick={() => void zoomOut({ duration: 0 })}><MinusIcon /></Button></Hint><Hint label={t("overviewGraph.zoomIn")}><Button variant="ghost" size="icon-sm" onClick={() => void zoomIn({ duration: 0 })}><PlusIcon /></Button></Hint><Hint label={t("overviewGraph.fit")}><Button variant="ghost" size="icon-sm" onClick={fitOperator}><MaximizeIcon /></Button></Hint><Hint label={t("overviewGraph.currentPane")}><Button variant="ghost" size="icon-sm" disabled={!current} onClick={() => { if (current) { setHighlightedSession(current.id); if (orbs.has(current.id)) { const point = positionOf(current.id); void flow.setCenter(point.x, point.y, { zoom: 1, duration: 0 }); } else centerProject(current.projectId); } }}><LocateFixedIcon /></Button></Hint><Hint label={t("overviewGraph.resetLayout")}><Button variant="ghost" size="icon-sm" onClick={resetLayout}><RotateCcwIcon /></Button></Hint></div>
      </ReactFlow> : <SessionList key={`${focus}:${includeResting}`} rows={model.agents} selected={activeSession} choose={chooseSession} />}</div>
      {agent ? <SessionPreview row={agent} model={model} actions={actions} openRecord={openRecord} close={close} choose={chooseSession} /> : <ProjectColumn deviceId={scopedDevice} projectId={projectId} tool={tool} model={model} query={query} setQuery={setQuery} hidden={hiddenProjects} toggle={toggleProject} point={setPointedProject} start={starts ? startInProject : null} locate={(summary) => summary.admitted ? centerProject(summary.id) : useUiStore.getState().setOverview({ projectId: summary.project.workspace.id })} choose={chooseSession} show={showFound} actions={actions} />}
    </div> : null}
  </div>;
}

/** The drawn root of a session's team: its nearest drawn ancestor with no drawn parent. */
function teamRootOf(id: string, parents: ReadonlyMap<string, string | null>): string {
  const seen = new Set([id]);
  let root = id;
  for (let parent = parents.get(root); parent && !seen.has(parent); parent = parents.get(root)) { seen.add(parent); root = parent; }
  return root;
}

/** Who to answer for a root whose turn it is: the root itself when it asks, else the first descendant that does. */
function askingPane(row: GraphAgent, model: OverviewGraphModel): string {
  if (row.agent.demand !== "none") return row.agent.pane_id;
  return overviewGraphTeam(row, model).find((member) => member.row.activity === "turn" && member.row.agent.demand !== "none")?.row.agent.pane_id ?? row.agent.pane_id;
}

/** With nothing chosen, the side column lists the projects with their states, then what waits on the operator.
 * Its search finds projects by name and sessions by their own words; a found session is shown on the map. */
function ProjectColumn({ deviceId, projectId, tool, model, query, setQuery, hidden, toggle, point, start, locate, choose, show, actions }: { deviceId: string; projectId: string | null; tool: ToolCell | null; model: OverviewGraphModel; query: string; setQuery: (value: string) => void; hidden: ReadonlySet<string>; toggle: (id: string) => void; point: (id: string | null) => void; start: ((workspaceId: string) => void) | null; locate: (summary: ProjectSummary) => void; choose: (id: string, target: HTMLElement) => void; show: (id: string, target: HTMLElement) => void; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const needle = query.trim().toLocaleLowerCase();
  const summaries = model.summaries.filter((summary) => summary.project.workspace.label.toLocaleLowerCase().includes(needle)).sort((a, b) => a.project.workspace.label.localeCompare(b.project.workspace.label, undefined, { numeric: true }) || a.id.localeCompare(b.id));
  // A project's name already stands for its sessions, so a session is listed only for its own words.
  const found = needle ? model.allAgents.filter((row) => graphSessionMatches(row, needle)).sort((a, b) => a.agent.identity_label.localeCompare(b.agent.identity_label, undefined, { numeric: true }) || a.id.localeCompare(b.id)) : [];
  // Enter takes the first found session, else moves to the first found project still on the map.
  const takeFirst = (target: HTMLElement) => { if (found[0]) show(found[0].id, target); else { const first = summaries.find((summary) => !hidden.has(summary.id)); if (first) locate(first); } };
  // Every root whose turn it is, drawn, folded or hidden, so the list agrees with the projects' My turn counts.
  const waiting = model.allAgents.filter((row) => model.roots.has(row.id) && row.activity === "turn");
  // A mission no row carries waits here too, first, as the device's Needs You counts it (PRD mission-node-simple B14),
  // or in a tool's cell as the tool's turn counts it (PRD hide-external-control B40);
  // a map narrowed to one project lists that project's missions only.
  const missions = useMissionAsks(deviceId, projectId, tool);
  const automations = useOverviewAutomationAsks(deviceId, projectId, tool);
  const looks = useOverviewAutomationLooks(deviceId, projectId, tool);
  const desks = useOverviewDeskAsks(deviceId, projectId, tool);
  // The asks stand among the agents by the 태스크 list's one rule (PRD hide-bot-threads D-29).
  const lines = standOwnAsks(waiting, ownAsksOf(missions, automations, looks, desks), deviceId, () => deviceId, (row) => row.agent.state.request_since);
  const heading = t(tool ? "taskLens.tool.group.needs_you" : "overviewGraph.waiting");
  const waitingLine = (row: (typeof waiting)[number]) => <div key={row.id} className="og-ask" data-graph-ask={row.agent.pane_id}>
      <button type="button" className="og-ask-who" title={row.agent.profile ? agentWithProfile(t, row.agent) : undefined} aria-label={rowAccessibleName(t, row.agent, row.device)} onClick={(event) => choose(row.id, event.currentTarget)}><AgentMark kind={row.agent.agent_kind} profile={row.agent.profile} /><span><AgentRecordTitle agent={row.agent} /></span><small>{row.project.label}</small>{hidden.has(row.projectId) ? <small className="og-hidden-mark">{t("overviewGraph.hiddenProject")}</small> : null}</button>
      {/* A tool's agent leads its line with the tool's name, as its sidebar row does (PRD hide-external-control B31); never inside the tool's own cell. */}
      <p><ToolLed tool={row.agent.tool}>{row.agent.human_turn ? <HumanTurnLine turn={row.agent.human_turn} copy={actions.copyText} /> : row.agent.state.ask ? askWhat(t, row.agent.state.ask.verb, row.agent.state.ask.what, row.agent.state.ask.subject) : <GraphLine agent={row.agent} />}</ToolLed></p>
      <Button variant="secondary" size="sm" onClick={() => actions.openAgent(askingPane(row, model))}>{t("overviewGraph.answer")}</Button>
      {row.agent.human_turn ? <HumanTurnDone turn={row.agent.human_turn} actions={actions} /> : null}
    </div>;
  return <aside className="og-navigator" aria-label={t("overviewGraph.projects")} data-graph-projects="true">
    <Input aria-label={t("overviewGraph.find")} placeholder={t("overviewGraph.find")} value={query} onChange={(event) => setQuery(event.target.value)} onKeyDown={(event) => { if (event.key === "Enter" && !composingKey(event)) { event.preventDefault(); takeFirst(event.currentTarget); } }} />
    {needle && !summaries.length && !found.length ? <p className="og-no-match">{t("overviewGraph.noMatch")}</p> : null}
    <div className="og-project-list">{summaries.map((summary) => {
      const label = summary.project.workspace.label;
      const off = hidden.has(summary.id);
      // Folding is the map's (its name's button, the folded circle, Fold all); the row only hides, and its `+` starts an agent there (PRD overview-graph-remembered D-02, D-03).
      const eye = t(off ? "overviewGraph.revealProject" : "overviewGraph.hideProject", { project: label });
      const startIn = t("sidebar.startAgentIn", { name: label });
      return <div key={summary.id} data-graph-project-row={summary.project.workspace.id} data-hidden={off} onPointerEnter={() => point(summary.id)} onPointerLeave={() => point(null)} onFocus={() => point(summary.id)} onBlur={() => point(null)}>
        <button type="button" aria-label={t("overviewGraph.locateProject", { project: label })} disabled={off} onClick={() => locate(summary)}><strong>{label}</strong><GraphStateCounts summary={summary} /><span className="og-count">{summary.sessions}</span></button>
        {start ? <Hint label={startIn}><Button variant="ghost" size="icon-sm" className="og-row-start" aria-label={startIn} data-graph-project-row-start={summary.project.workspace.id} onClick={() => start(summary.project.workspace.id)}><PlusIcon /></Button></Hint> : null}
        <Hint label={eye}><Button variant="ghost" size="icon-sm" className="og-eye" aria-pressed={off} aria-label={eye} disabled={!summary.admitted} onClick={() => toggle(summary.id)}>{off ? <EyeOffIcon /> : <EyeIcon />}</Button></Hint>
      </div>;
    })}</div>
    {found.length > 0 ? <section className="og-found" aria-label={t("overviewGraph.foundSessions")} data-graph-found="true">
      <h3>{t("overviewGraph.foundSessions")} <span>{found.length}</span></h3>
      {found.slice(0, FOUND_LIMIT).map((row) => <button key={row.id} type="button" data-graph-found-session={row.agent.pane_id} title={row.agent.profile ? agentWithProfile(t, row.agent) : undefined} aria-label={[rowAccessibleName(t, row.agent, row.device), row.project.label, row.checkout.branch ?? row.checkout.label].join(", ")} onClick={(event) => show(row.id, event.currentTarget)}><StatusMark mark={row.agent.mark} human={row.agent.human_turn !== undefined} /><AgentMark kind={row.agent.agent_kind} profile={row.agent.profile} /><span><AgentRecordTitle agent={row.agent} /></span><small>{row.project.label}</small>{hidden.has(row.projectId) ? <small className="og-hidden-mark">{t("overviewGraph.hiddenProject")}</small> : null}</button>)}
      {found.length > FOUND_LIMIT ? <p className="og-no-match">{t("overviewGraph.moreFound", { count: found.length - FOUND_LIMIT })}</p> : null}
    </section> : null}
    {waiting.length + missions.length + automations.length + looks.length + desks.length > 0 ? <section className="og-waiting" aria-label={heading}>
      <h3>{heading}{tool ? <> <span>{waiting.length + missions.length + automations.length + looks.length + desks.length}</span></> : null}</h3>
      <div className="og-ask-list">
      {lines.map((line) => "own" in line ? <OverviewOwnAsk key={ownAskKey(line.own)} own={line.own} actions={actions} /> : waitingLine(line.row))}
      </div>
    </section> : null}
  </aside>;
}

/** A mission waiting on the operator with no row to carry it, as the Overview lists it. */
function OverviewMissionAsk({ ask, actions }: { ask: MissionAsk; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const place = useMissionPlace(ask);
  // The mission's mark stands where an agent's logo does on the asks under it, and its project where theirs is.
  return <div className="og-ask" data-graph-mission-ask={ask.mission.id}>
    <Button variant="text" size="inline" className="og-ask-who flex justify-start font-normal" aria-label={[ask.mission.title, t("mission.attention"), missionAskWhat(ask, t), place].filter(Boolean).join(", ")} onClick={() => actions.openMission(ask.mission.id)}><KindIcon kind="mission" className="size-(--size-agent-badge-compact)" /><span>{ask.mission.title}</span>{place ? <small>{place}</small> : null}</Button>
    <p><MissionAskLine ask={ask} /></p>
    <MissionAskChoices ask={ask} actions={actions} />
  </div>;
}

/** An automation stopped for a person to fix, as the Overview lists it (PRD automations B23). */
function OverviewAutomationAsk({ ask, actions }: { ask: AutomationAsk; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  return <div className="og-ask" data-graph-automation-ask={ask.automation.id}>
    <Button variant="text" size="inline" className="og-ask-who flex justify-start font-normal" aria-label={t("automationScreen.open", { name: ask.automation.name })} onClick={() => actions.openAutomation(ask.automation.id)}><AutomationMark kind={isOnce(ask.automation) ? "once" : "repeat"} /><span>{ask.automation.name}</span></Button>
    <p><AutomationAskLine ask={ask} /></p>
    <AutomationAskChoices ask={ask} actions={actions} />
  </div>;
}

/** A once automation whose run ended, as the Overview lists it (mission-104 S-4): the clock, its name, how the run ended and its answer; it opens the run. */
function OverviewAutomationLook({ look, actions }: { look: AutomationLook; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  return <div className="og-ask" data-graph-automation-look={look.automation.id}>
    <Button variant="text" size="inline" className="og-ask-who flex justify-start font-normal" aria-label={t("automationScreen.open", { name: look.automation.name })} onClick={() => actions.openAutomation(look.automation.id, look.automation.look_run ?? null)}><AutomationMark kind="once" /><span>{look.automation.name}</span></Button>
    <p className="flex min-w-0 flex-col"><LookLine run={look.run} /><AutomationLookAnswer look={look} /></p>
  </div>;
}

function ownAsksOf(missions: readonly MissionAsk[], automations: readonly AutomationAsk[], looks: readonly AutomationLook[], desks: readonly DeskAsk[]): OwnAsk[] {
  return [...missionOwnAsks(missions), ...automationOwnAsks(automations, looks), ...deskOwnAsks(desks)];
}

/** One own ask's line in the Overview's waiting list. */
function OverviewOwnAsk({ own, actions }: { own: OwnAsk; actions: Actions }) {
  if (own.kind === "mission") return <OverviewMissionAsk ask={own.ask} actions={actions} />;
  if (own.kind === "automation") return <OverviewAutomationAsk ask={own.ask} actions={actions} />;
  if (own.kind === "desk") return <OverviewDeskAsk ask={own.ask} actions={actions} />;
  return <OverviewAutomationLook look={own.ask} actions={actions} />;
}

/** A Hide Bot thread that asks the operator, as the Overview lists it (PRD hide-bot-threads D-29; Hide Bot 2 B18): its bot's face, its first post and the bot's name with what it asks; it opens the thread's replies. */
function OverviewDeskAsk({ ask, actions }: { ask: DeskAsk; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const { bot, line } = useAskBot(ask);
  return <div className="og-ask" data-graph-desk-ask={ask.thread}>
    <Button variant="text" size="inline" className="og-ask-who flex justify-start font-normal" aria-label={[ask.title, bot ? null : t("desk.name"), line].filter(Boolean).join(", ")} onClick={() => actions.openDeskThread(ask.thread, undefined, { reply: true })}><AskFace bot={bot} /><span>{ask.title}</span></Button>
    <p className="text-warning">{line}</p>
  </div>;
}

/** The device's Hide Bot threads that ask, on a map of every project; a thread is no project's, and never a tool's. */
function useOverviewDeskAsks(deviceId: string, projectId: string | null, tool: ToolCell | null): DeskAsk[] {
  const asks = useDeskAsks(deviceId);
  return projectId === null && tool === null ? asks : NO_DESK_ASKS;
}

const NO_DESK_ASKS: DeskAsk[] = [];

/** The device's once automations whose run ended, where its automations stopped for a person are listed. */
function useOverviewAutomationLooks(deviceId: string, projectId: string | null, tool: ToolCell | null): AutomationLook[] {
  const looks = useAutomationLooks(deviceId);
  return projectId === null && tool === null ? looks : NO_AUTOMATION_LOOKS;
}

const NO_AUTOMATION_LOOKS: AutomationLook[] = [];

/** The device's automations stopped for a person, on a map of every project; an automation is no project's, and never a tool's. */
function useOverviewAutomationAsks(deviceId: string, projectId: string | null, tool: ToolCell | null): AutomationAsk[] {
  const asks = useAutomationAsks(deviceId);
  return projectId === null && tool === null ? asks : NO_AUTOMATION_ASKS;
}

const NO_AUTOMATION_ASKS: AutomationAsk[] = [];

/** The missions and automations waiting on the operator, or the missions on the tool in its cell, when the map draws no session: the same items the project column lists beside its sessions. */
function OverviewMissionAsks({ deviceId, projectId, tool, actions }: { deviceId: string; projectId: string | null; tool: ToolCell | null; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const missions = useMissionAsks(deviceId, projectId, tool);
  const automations = useOverviewAutomationAsks(deviceId, projectId, tool);
  const looks = useOverviewAutomationLooks(deviceId, projectId, tool);
  const desks = useOverviewDeskAsks(deviceId, projectId, tool);
  if (missions.length + automations.length + looks.length + desks.length === 0) return null;
  const heading = t(tool ? "taskLens.tool.group.needs_you" : "overviewGraph.waiting");
  return <section className="og-waiting og-waiting-alone" aria-label={heading} data-graph-mission-asks="true">
    <h3>{heading}{tool ? <> <span>{missions.length + automations.length + looks.length + desks.length}</span></> : null}</h3>
    <div className="og-ask-list">
      {standOwnAsks([], ownAsksOf(missions, automations, looks, desks), deviceId, () => deviceId, () => null).map((line) => "own" in line ? <OverviewOwnAsk key={ownAskKey(line.own)} own={line.own} actions={actions} /> : null)}
    </div>
  </section>;
}

/** A pair's counts as the chosen session sees them: what it sent and what it received. */
function exchange(pair: Communication, self: string) {
  const sent = pair.directions.filter((row) => row.from === self).reduce((total, row) => total + row.letters, 0);
  return { other: pair.source === self ? pair.target : pair.source, sent, received: pair.letters - sent, letters: pair.letters };
}

function SessionPreview({ row, model, actions, openRecord, close, choose }: { row: GraphAgent; model: OverviewGraphModel; actions: Actions; openRecord: (session: WorkSession) => void; close: () => void; choose: (id: string, target: HTMLElement) => void }) {
  const { t } = useInterfaceTranslation();
  const session = sessionOfAgent(row.agent);
  const team = overviewGraphTeam(row, model);
  const rows = new Map(model.allAgents.map((one) => [one.id, one]));
  const talks = model.communication.filter((pair) => pair.source === row.id || pair.target === row.id).map((pair) => exchange(pair, row.id)).filter((talk) => rows.has(talk.other));
  const ask = row.agent.state.ask;
  const launch = launchWords(row);
  return <aside className="og-details overview-narrow:absolute overview-narrow:inset-y-0 overview-narrow:right-0 overview-narrow:shadow-overlay" aria-label={t("overviewGraph.preview")} data-graph-preview="true">
    <div className="og-details-head"><strong><AgentMark kind={row.agent.agent_kind} profile={row.agent.profile} /><AgentRecordTitle agent={row.agent} />{starred(row.agent) ? <RevisitStar className="ml-xxs" /> : null}</strong><Hint label={t("overviewGraph.close")}><Button variant="ghost" size="icon-sm" onClick={close}><XIcon /></Button></Hint></div>
    <p className="og-detail-status"><StatusMark mark={row.agent.mark} human={row.agent.human_turn !== undefined} />{markWords(t, row.agent)}</p>
    <p className="og-context">{row.project.label} · {row.checkout.branch ?? row.checkout.label}{row.device ? ` · ${row.device}` : ""}</p>
    <p className="og-context">{agentWithProfile(t, row.agent)}{launch ? ` · ${t("overviewGraph.launchModel", { model: launch })}` : ""}</p>
    {!ask && hasGraphLine(row.agent) ? <div className="og-now"><b>{t("overviewGraph.now")}</b><GraphLine agent={row.agent} /></div> : null}
    {ask ? <div className="og-ask"><small>{t("overviewGraph.asks")}</small><p>{row.agent.human_turn ? <HumanTurnLine turn={row.agent.human_turn} copy={actions.copyText} /> : askWhat(t, ask.verb, ask.what, ask.subject)}</p>{row.agent.human_turn ? <HumanTurnDone turn={row.agent.human_turn} actions={actions} /> : null}</div> : null}
    <div className="og-details-actions"><Button variant="outline" size="sm" onClick={() => actions.openAgent(row.agent.pane_id)}>{t("overviewGraph.openSession")}</Button>{session ? <Button variant="secondary" size="sm" onClick={() => openRecord(session)}>{t("overviewGraph.openRecord")}</Button> : null}</div>
    {team.length > 0 ? <section className="og-team-list" aria-label={t("overviewGraph.team", { count: team.length })}><h3>{t("overviewGraph.team", { count: team.length })}</h3>{team.map(({ row: member, depth }) => <button key={member.id} type="button" style={{ paddingInlineStart: `calc(var(--spacing-md) * ${depth - 1})` }} aria-label={rowAccessibleName(t, member.agent, member.device)} onClick={(event) => choose(member.id, event.currentTarget)}><StatusMark mark={member.agent.mark} human={member.agent.human_turn !== undefined} /><span><AgentRecordTitle agent={member.agent} /></span><small>{markWords(t, member.agent)}</small></button>)}</section> : null}
    {talks.length > 0 ? <section className="og-talks" aria-label={t("overviewGraph.counterparts")}><h3>{t("overviewGraph.counterparts")}</h3>{talks.map((talk) => { const other = rows.get(talk.other)!; return <div key={talk.other} title={[other.agent.profile ? agentWithProfile(t, other.agent) : null, t("overviewGraph.letterCount", { count: talk.letters })].filter(Boolean).join("\n")}><AgentMark kind={other.agent.agent_kind} profile={other.agent.profile} /><span><AgentRecordTitle agent={other.agent} />{other.agent.profile ? <span className="sr-only">, {agentWithProfile(t, other.agent)}</span> : null}</span><small>{[talk.sent ? t("overviewGraph.sent", { count: talk.sent }) : null, talk.received ? t("overviewGraph.received", { count: talk.received }) : null].filter(Boolean).join(" · ")}</small></div>; })}</section> : null}
  </aside>;
}

function SessionList({ rows, selected, choose }: { selected: string | null; rows: readonly GraphAgent[]; choose: (id: string, target: HTMLElement) => void }) {
  const { t } = useInterfaceTranslation();
  const [page, setPage] = useState(0);
  const [query, setQuery] = useState("");
  const needle = query.trim().toLocaleLowerCase();
  const filtered = rows.filter((row) => graphSessionMatches(row, needle) || row.project.label.toLocaleLowerCase().includes(needle));
  const pages = Math.max(1, Math.ceil(filtered.length / PAGE_SIZE));
  const current = Math.min(page, pages - 1);
  return <div className="og-list" data-graph-session-list="true">
    <Input aria-label={t("overviewGraph.findSession")} placeholder={t("overviewGraph.findSession")} value={query} onChange={(event) => { setQuery(event.target.value); setPage(0); }} />
    {filtered.length === 0 ? <p>{t("overviewGraph.filteredEmpty")}</p> : null}
    {filtered.slice(current * PAGE_SIZE, (current + 1) * PAGE_SIZE).map((row) => <button key={row.id} type="button" title={row.agent.profile ? agentWithProfile(t, row.agent) : undefined} aria-label={[rowAccessibleName(t, row.agent, row.device), starred(row.agent) ? t("taskLens.revisit.starred") : null, row.project.label, row.checkout.label].filter(Boolean).join(", ")} aria-pressed={selected === row.id} onClick={(event) => choose(row.id, event.currentTarget)}><AgentMark kind={row.agent.agent_kind} profile={row.agent.profile} /><span className="og-list-name"><strong><AgentRecordTitle agent={row.agent} />{starred(row.agent) ? <RevisitStar className="ml-xxs" /> : null}</strong><small>{row.project.label} · {row.checkout.label}</small></span><StatusMark mark={row.agent.mark} human={row.agent.human_turn !== undefined} /><span>{markWords(t, row.agent)}</span></button>)}
    {pages > 1 ? <div className="og-pagination"><Button variant="ghost" size="sm" disabled={current === 0} onClick={() => setPage(current - 1)}>{t("overviewGraph.previous")}</Button><span>{t("overviewGraph.page", { page: current + 1, pages })}</span><Button variant="ghost" size="sm" disabled={current + 1 === pages} onClick={() => setPage(current + 1)}>{t("overviewGraph.next")}</Button></div> : null}
  </div>;
}
