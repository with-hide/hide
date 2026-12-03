import { BaseEdge, EdgeLabelRenderer, Handle, Position, useReactFlow, type Edge, type EdgeProps, type Node, type NodeProps } from "@xyflow/react";
import { ChevronsDownUpIcon, GitBranchIcon, MailIcon, PlusIcon } from "lucide-react";
import { useId, type FocusEvent } from "react";
import { AgentMark } from "./AgentMark";
import { agentWithProfile, badgeParts, lineParts, markName, rowAccessibleName, rowLine, sidebarLine } from "./agentRow";
import { AgentRecordTitle } from "./components/agent-record-title";
import { AskLine } from "./components/agent-tree";
import { ToolLed } from "./components/tool-mark";
import { RevisitStar, starred } from "./components/revisit-mark";
import { RowLineText } from "./components/row-line-text";
import { StatusMark } from "./components/status-mark";
import { Button } from "./components/ui/button";
import { Hint } from "./components/ui/tooltip";
import { useInterfaceTranslation } from "./i18n/client";
import { BotFace } from "./components/bot-mark";
import { cn } from "./lib/utils";
import type { GraphAgent, GraphProject, ProjectSummary } from "./overviewGraphModel";
import type { ProjectAccent } from "./overviewGraphLines";
import type { AgentRow } from "./snapshot";

/** Custom button focus follows the same viewport rule as React Flow's node focus. */
function useRevealNode(id: string) {
  const flow = useReactFlow();
  return (target: HTMLElement) => {
    const canvas = target.closest(".react-flow")?.getBoundingClientRect();
    const box = target.getBoundingClientRect();
    if (!canvas || box.left >= canvas.left && box.right <= canvas.right && box.top >= canvas.top && box.bottom <= canvas.bottom) return;
    const node = flow.getInternalNode(id);
    if (!node) return;
    const { x, y } = node.internals.positionAbsolute;
    void flow.setCenter(x + (node.measured.width ?? 0) / 2, y + (node.measured.height ?? 0) / 2, { zoom: flow.getViewport().zoom, duration: 0 });
  };
}

/** A map control's focus handler: reached from the keyboard, its node comes into view as a session's does. */
function useRevealOnKeyboardFocus(id: string) {
  const reveal = useRevealNode(id);
  return (event: FocusEvent<HTMLElement>) => { if (event.currentTarget.matches(":focus-visible")) reveal(event.currentTarget); };
}

/**
 * The map's centre: the operator (`나`), whose `start` opens the start panel on no project, as ⌘K's Start an agent
 * does (issue 2514), or in an external tool's cell the tool, drawn with its rail tile's letters and no `+`, since
 * what the operator starts is never the tool's work (PRD hide-external-control B40).
 */
/** `glyph` is the operator's word, or a bot's name, whose face fills the circle. */
export type OperatorNode = Node<{ label: string; glyph: string; tool: string | null; startLabel: string; start: (() => void) | null }, "operator">;
/** The dashed circle where a project's next session would stand; pressing it starts one there (issue 2514). */
export type StartSlotNode = Node<{ workspaceId: string; label: string; accent: ProjectAccent; muted: boolean; start: (workspaceId: string) => void }, "start">;
/** The map's Add project place, in free space among the projects (issue 2514). */
export type AddProjectNode = Node<{ label: string; add: () => void }, "addProject">;
/** A project's name above its sessions, in the project's color; dragging it moves the whole project. */
/** `muted`: the side column's search found nothing of this project. */
export type ProjectNode = Node<{ group: GraphProject; accent: ProjectAccent; current: boolean; emphasized: boolean; muted: boolean; fold: (id: string) => void; point: (id: string | null) => void }, "project">;
/** The soft light behind a project's sessions, fading to nothing at its edge. */
export type GlowNode = Node<{ accent: ProjectAccent; emphasized: boolean }, "glow">;
/** A folded project: one circle with its name and counts. */
export type ClusterNode = Node<{ summary: ProjectSummary; accent: ProjectAccent; orb: number; emphasized: boolean; muted: boolean; unfold: (id: string) => void; point: (id: string | null) => void; start: ((workspaceId: string) => void) | null }, "cluster">;
export type TeamNode = Node<{ path: string; width: number; height: number; selected: boolean }, "team">;
/** A team root's fold: how many descendants, their states, and whether they are folded away. */
export type TeamFold = { count: number; turn: number; going: number; done: number; folded: boolean; toggle: () => void };
export type SessionNode = Node<{ row: GraphAgent; root: boolean; branch: string | null; context: boolean; muted: boolean; highlighted: boolean; current: boolean; team: TeamFold | null; highlight: (id: string | null, focus: boolean) => void; choose: (id: string, target: HTMLElement) => void }, "session">;
/** A straight relationship between two orbs, already trimmed to their edges; it carries no words. */
/** A line's letters and typed inputs, summed over both directions, and its hint saying them per direction. */
export type ExchangeBadge = { letters: number; label: string };
export type LineEdge = Edge<{ x1: number; y1: number; x2: number; y2: number; exchange?: ExchangeBadge }, "line">;

/** Handles are invisible routing anchors; no connection can be edited. */
function Ports() {
  return <><Handle id="target" type="target" position={Position.Left} /><Handle id="source" type="source" position={Position.Right} /></>;
}

/** A mark and count for each nonzero state a project's sessions are in: 내 차례, 진행 중, 읽을 것. */
export function GraphStateCounts({ summary }: { summary: Pick<ProjectSummary, "turn" | "working" | "results"> }) {
  const { t } = useInterfaceTranslation();
  return <span className="og-state-counts">{badgeParts({ turn: summary.turn, going: summary.working, done: summary.results }).map((part) => <span key={part.state} data-state={part.state}><StatusMark mark={part.mark} /><span>{markName(t, part.mark as "turn" | "going" | "done")} <b>{part.count}</b></span></span>)}</span>;
}

/** The line a session's second row reads from: its sidebar line, or its quiet sentence. */
const graphRowLine = (agent: AgentRow) => sidebarLine(agent) ?? rowLine(agent);

/** Whether a session has anything to say on its second row. */
export const hasGraphLine = (agent: AgentRow) => Boolean(agent.state.ask || graphRowLine(agent));

/** The model and effort Hide launched a session with, as chosen ("opus · high"); null without a proved launch. */
export const launchWords = (row: Pick<GraphAgent, "launchModel" | "launchEffort">) => [row.launchModel, row.launchEffort].filter(Boolean).join(" · ") || null;

/** What a session does now, as its sidebar row says it, or what it asks the operator. */
export function GraphLine({ agent, className }: { agent: AgentRow; className?: string }) {
  const { t } = useInterfaceTranslation();
  if (agent.state.ask) return <AskLine ask={agent.state.ask} className={className} />;
  const line = graphRowLine(agent);
  return line ? <RowLineText data-agent-line={line.mode} parts={lineParts(t, agent, line)} className={className} /> : null;
}

// The `+` controls below on nodes that do not drag leave `nopan` off: a drag that starts on one pans the map,
// and the map's pan swallows the click that would follow it, as a drag across the canvas does (issue 2514).
export function OperatorGraphNode({ id, data }: NodeProps<OperatorNode>) {
  const reveal = useRevealOnKeyboardFocus(id);
  // The circle is a picture; only its `+` badge on the rim is pressed.
  return <div className="og-operator" data-graph-center={data.tool ?? "operator"}><Ports /><span role="img" aria-label={data.label} className={cn(data.tool && "size-full overflow-hidden rounded-full")}>{data.tool ? <BotFace name={data.glyph} size="tile" className="size-full rounded-full" /> : <span aria-hidden="true">{data.glyph}</span>}</span>
    {data.start ? <Hint label={data.startLabel}><Button variant="secondary" size="inline" className="og-operator-start nodrag" aria-label={data.startLabel} data-graph-operator-start="true" onFocus={reveal} onClick={data.start}><PlusIcon aria-hidden="true" /></Button></Hint> : null}
  </div>;
}

/** Same size as a root session's circle, dashed and faint, so it never reads as a session; no line ties it to anyone. */
export function StartSlotGraphNode({ id, data }: NodeProps<StartSlotNode>) {
  const reveal = useRevealOnKeyboardFocus(id);
  return <div className="og-start-slot" data-accent={data.accent} data-muted={data.muted}>
    <Hint label={data.label}><Button variant="ghost" size="inline" className="og-start-slot-orb nodrag" aria-label={data.label} data-graph-start-slot={data.workspaceId} onFocus={reveal} onClick={() => data.start(data.workspaceId)}><PlusIcon aria-hidden="true" /></Button></Hint>
  </div>;
}

/** A dashed, rounded place with its words; pressing it is the sidebar's Add project. */
export function AddProjectGraphNode({ id, data }: NodeProps<AddProjectNode>) {
  const reveal = useRevealOnKeyboardFocus(id);
  return <Button variant="ghost" size="inline" className="og-add-project nodrag" data-graph-add-project="true" onFocus={reveal} onClick={data.add}><PlusIcon aria-hidden="true" />{data.label}</Button>;
}

/** A folded project's `+` beside its name, as the sidebar's project row has it: the start panel on that project.
 * Like the folded circle it is one of the project's drag handles, so a drag from it moves the project and the
 * drag swallows the click; a draggable node never pans the map. */
function ProjectStartButton({ nodeId, workspaceId, label, start }: { nodeId: string; workspaceId: string; label: string; start: (workspaceId: string) => void }) {
  const { t } = useInterfaceTranslation();
  const reveal = useRevealOnKeyboardFocus(nodeId);
  const name = t("sidebar.startAgentIn", { name: label });
  return <Hint label={name}>
    <Button variant="ghost" size="inline" className="og-project-start og-cluster-drag nopan" aria-label={name} data-graph-project-start={workspaceId} onFocus={reveal} onClick={() => start(workspaceId)}><PlusIcon aria-hidden="true" /></Button>
  </Hint>;
}

export function ProjectGraphNode({ data }: NodeProps<ProjectNode>) {
  const { t } = useInterfaceTranslation();
  const label = data.group.project.workspace.label;
  const id = data.group.id;
  // The name drags the project; the fold button beside it is not part of the drag handle. Folding
  // replaces this node under the pointer, so no pointer leave arrives and the emphasis ends with the fold.
  return <div className="og-project" data-graph-project={data.group.project.workspace.id} data-current={data.current} data-emphasized={data.emphasized} data-muted={data.muted} data-accent={data.accent} onPointerEnter={() => data.point(id)} onPointerLeave={() => data.point(null)} onFocus={() => data.point(id)} onBlur={() => data.point(null)}>
    <span className="og-project-name og-project-drag" title={t("overviewGraph.dragProject", { project: label })}>{label}</span>
    <button type="button" className="og-project-fold nodrag nopan" aria-label={t("overviewGraph.foldProject", { project: label })} title={t("overviewGraph.foldProject", { project: label })} onClick={() => { data.point(null); data.fold(id); }}><ChevronsDownUpIcon aria-hidden="true" /></button>
  </div>;
}

export function GlowGraphNode({ id, data, width, height }: NodeProps<GlowNode>) {
  const gradient = `og-glow-${useId().replace(/:/g, "")}`;
  return <svg className="og-glow" width={width} height={height} aria-hidden="true" data-glow={id} data-accent={data.accent} data-emphasized={data.emphasized}>
    <defs><radialGradient id={gradient}><stop offset="0%" className="og-glow-core" /><stop offset="100%" className="og-glow-edge" /></radialGradient></defs>
    <circle cx={(width ?? 0) / 2} cy={(height ?? 0) / 2} r={(width ?? 0) / 2} fill={`url(#${gradient})`} />
  </svg>;
}

/** A folded project stands as one circle in its project's colour, with its glow and its name at the
 * expanded size; the operator's turn inside is a badge on the circle, so the border keeps the colour.
 * Choosing it unfolds the project, dragging it moves the project. */
export function ClusterGraphNode({ id, data }: NodeProps<ClusterNode>) {
  const { t } = useInterfaceTranslation();
  const { summary } = data;
  const label = summary.project.workspace.label;
  return <div className="og-cluster" data-graph-cluster={summary.project.workspace.id} data-accent={data.accent} data-emphasized={data.emphasized} data-muted={data.muted} onPointerEnter={() => data.point(summary.id)} onPointerLeave={() => data.point(null)} onFocus={() => data.point(summary.id)} onBlur={() => data.point(null)}>
    <Ports />
    <button type="button" className="og-cluster-orb og-cluster-drag nopan" style={{ width: data.orb, height: data.orb }} aria-label={t("overviewGraph.unfoldProject", { project: label, count: summary.sessions })} onClick={() => { data.point(null); data.unfold(summary.id); }}>{summary.sessions}{summary.turn > 0 ? <span className="og-orb-state"><StatusMark mark="turn" /></span> : null}</button>
    <span className="og-cluster-name"><strong>{label}</strong>{data.start ? <ProjectStartButton nodeId={id} workspaceId={summary.project.workspace.id} label={label} start={data.start} /> : null}</span>
    <GraphStateCounts summary={summary} />
  </div>;
}

/** The dashed outline around a chosen team: its root and every delegated descendant. */
export function TeamGraphNode({ data }: NodeProps<TeamNode>) {
  return <svg className="og-team" data-selected={data.selected} width={data.width} height={data.height} aria-hidden="true"><path d={data.path} /></svg>;
}

export function SessionGraphNode({ id, data, selected }: NodeProps<SessionNode>) {
  const { t } = useInterfaceTranslation();
  const { row, root, branch, choose, highlight, team } = data;
  const reveal = useRevealNode(id);
  // The orb stands in the warning colour only for the operator's turn (the model's `activity`, the core's group); a read ask or a read View keeps its place on the map as an idle session.
  const asking = row.activity === "turn";
  const mark = asking || (row.agent.mark !== "turn" && row.agent.mark !== "look") ? row.agent.mark : "quiet";
  const launch = launchWords(row);
  return <div className="og-session" data-root={root} data-mark={mark} data-selected={selected} data-current={data.current} data-context={data.context} data-muted={data.muted} data-highlighted={data.highlighted} data-folded-turn={team?.folded === true && team.turn > 0} data-graph-session={row.agent.pane_id}>
    <Ports />
    <button type="button" className="og-session-target nopan" aria-label={[rowAccessibleName(t, row.agent, row.device), starred(row.agent) ? t("taskLens.revisit.starred") : null, data.current ? t("overviewGraph.currentPane") : null, data.context ? t("overviewGraph.context") : null, launch ? t("overviewGraph.launchModel", { model: launch }) : null, branch].filter(Boolean).join(", ")} aria-pressed={selected} onPointerEnter={() => highlight(row.id, false)} onPointerLeave={() => highlight(null, false)} onFocus={(event) => { if (event.currentTarget.matches(":focus-visible")) reveal(event.currentTarget); highlight(row.id, true); }} onBlur={() => highlight(null, true)} onClick={(event) => choose(row.id, event.currentTarget)}>
      {/* A delegated session is the same circle, smaller (its size comes from data-root). */}
      <span className="og-orb og-session-drag" title={[t("overviewGraph.dragSession", { session: row.agent.identity_label }), row.agent.profile ? agentWithProfile(t, row.agent) : null].filter(Boolean).join("\n")}><AgentMark kind={row.agent.agent_kind} profile={row.agent.profile} className="og-provider" /><span className="og-orb-state"><StatusMark mark={row.agent.mark} human={row.agent.human_turn !== undefined} /></span><SubagentOrbit count={row.agent.subagents} /></span>
      <strong className="og-session-title"><AgentRecordTitle agent={row.agent} />{starred(row.agent) ? <RevisitStar className="ml-xxs" /> : null}</strong>
      {launch ? <span className="og-session-launch" aria-hidden="true">{launch}</span> : null}
      {branch ? <span className="og-session-branch" aria-hidden="true"><GitBranchIcon aria-hidden="true" /><span>{branch}</span></span> : null}
      {/* A tool's agent leads its line with the tool's name, as its sidebar row does (PRD hide-external-control B31); never inside the tool's own cell. */}
      {root || asking ? <ToolLed tool={row.agent.tool} className={cn("og-session-line", asking && "og-asking")}><GraphLine agent={row.agent} /></ToolLed> : null}
    </button>
    {team ? <button type="button" className="og-team-chip nodrag nopan" data-folded={team.folded} data-turn={team.turn > 0} aria-expanded={!team.folded} aria-label={t(team.folded ? "overviewGraph.unfoldTeam" : "overviewGraph.foldTeam", { count: team.count })} onClick={team.toggle}>
      <span>{team.folded ? `+${team.count}` : team.count}</span>
      {team.folded ? <span className="og-team-states">{badgeParts({ turn: team.turn, going: team.going, done: team.done }).map((part) => <StatusMark key={part.state} mark={part.mark} />)}</span> : null}
    </button> : null}
  </div>;
}

/** The most subagent dots one circle carries; the session's name and hint say the exact count. */
export const ORBIT_DOTS_SHOWN = 8;

/** One small dot per subagent the session runs, evenly spaced round its circle and turning slowly; nothing for none (docs/UI_BEHAVIOR.md, Subagents). */
function SubagentOrbit({ count }: { count: number | undefined }) {
  if (!count) return null;
  const shown = Math.min(count, ORBIT_DOTS_SHOWN);
  return <span aria-hidden="true" className="og-orbit" data-graph-subagents={count}>
    {Array.from({ length: shown }, (_, index) => <i key={index} style={{ ["--og-orbit-angle" as string]: `${(360 / shown) * index}deg` }} />)}
  </span>;
}

export function LineGraphEdge(props: EdgeProps<LineEdge>) {
  if (!props.data) return null;
  const { x1, y1, x2, y2 } = props.data;
  const path = `M ${x1},${y1} L ${x2},${y2}`;
  return <>
    <path className="og-edge-underlay" d={path} fill="none" />
    <BaseEdge id={props.id} path={path} interactionWidth={0} style={props.style} markerEnd={props.markerEnd} markerStart={props.markerStart} />
    {props.data.exchange ? <EdgeLabelRenderer><ExchangeCount {...props.data.exchange} x={(x1 + x2) / 2} y={(y1 + y2) / 2} /></EdgeLabelRenderer> : null}
  </>;
}

/** The badge at a line's middle: an envelope with its letters. */
function ExchangeCount({ letters, label, x, y }: ExchangeBadge & { x: number; y: number }) {
  return <Hint label={label} contentClassName="whitespace-pre-line">
    <span role="img" className="og-exchange nodrag nopan" style={{ transform: `translate(-50%, -50%) translate(${x}px, ${y}px)` }} data-graph-exchange="true">
      <span><MailIcon aria-hidden="true" />{letters}</span>
    </span>
  </Hint>;
}
