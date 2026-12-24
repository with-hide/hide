import { useMemo, type ReactNode } from "react";
import { DependencyGraphView, type EdgeLook, type OverlayEdge } from "./DependencyGraph";
import type { GraphEdge } from "./dependencyLayout";
import { dependencyNodes, missionDependency, missionOpen, neighbours, nodePace, nodeRepo } from "./missions";
import { layerDependencies } from "./projectBoard";
import type { Mission, MissionMapFlow, MissionNode, MissionNodeBrief } from "./snapshot";

const REPORT = "#report";
const NO_DEFECTS: GraphEdge[] = [];
/** The small cards the narrowest phone shows beside each other. */
const PHONE_ACROSS = 3;

// The desktop and phone share the nodes, dependency layout and edge styling; the report sink is the desktop's.
type GraphCard<N> = { key: string; node: N | null };

type GraphNode = Pick<MissionNodeBrief, "key" | "title" | "depends_on" | "status" | "kind" | "blocked" | "agent_runtime" | "work" | "repos"> & Pick<MissionNode, "base_pr"> & { prs: { number: number; repo?: string }[] };

export function MissionGraph<N extends GraphNode>({ mission, flow, selected, onSelect, defects = NO_DEFECTS, drawNode, report, size }: {
  mission: Pick<Mission, "status"> & { nodes: N[] };
  flow: MissionMapFlow;
  selected: string | null;
  onSelect: (key: string) => void;
  defects?: GraphEdge[];
  drawNode: (node: N, selected: boolean, dimmed: boolean, onSelect: () => void) => ReactNode;
  /** The card every finished branch ends in; the phone's map, drawn small (`size`), has none. */
  report?: (dimmed: boolean) => ReactNode;
  size?: "phone";
}) {
  const nodes = mission.nodes;
  const reports = report !== undefined;
  const graph = useMemo(() => {
    const shown = new Set(nodes.map((node) => node.key));
    const cards: GraphCard<N>[] = [...nodes.map((node) => ({ key: node.key, node })), ...(reports ? [{ key: REPORT, node: null }] : [])];
    const byKey = new Map(cards.map((card) => [card.key, card]));
    const depended = new Set(nodes.flatMap(dependencyNodes));
    const blockers = (card: GraphCard<N>): GraphCard<N>[] => {
      // Every node no other node waits on ends in the report.
      if (!card.node) return nodes.filter((node) => !depended.has(node.key)).map((node) => byKey.get(node.key)!);
      return dependencyNodes(card.node)
        .filter((key) => shown.has(key))
        .map((key) => byKey.get(key)!);
    };
    const { layers: [first = [], ...later], edges, unrelated } = layerDependencies(cards, (card) => card.key, blockers);
    // With no report to end in, a step nothing waits on may stand alone: it starts now, so it is on the top row.
    return { layers: [[...first, ...unrelated], ...later], edges, unrelated: [] };
  }, [nodes, reports]);
  const byKey = useMemo(() => new Map(nodes.map((node) => [node.key, node])), [nodes]);
  // A pick keeps itself and every card one edge away lit, the defect edges included (B30).
  const lit = selected ? neighbours([...graph.edges, ...defects], selected) : null;
  const away = (edge: GraphEdge) => selected !== null && edge.from !== selected && edge.to !== selected;
  const edgeLook = (edge: GraphEdge): EdgeLook => {
    const from = byKey.get(edge.from);
    const to = byKey.get(edge.to);
    const dimmed = away(edge);
    // An edge on a finish line of the node it leaves names that line (`c1`), the waiting node starting on it rather than on its merge.
    const lines = to ? to.depends_on.map(missionDependency).flatMap((dependency) => (dependency.node === edge.from && dependency.line ? [dependency.line] : [])) : [];
    const label = lines.length > 0 ? lines.join(" ") : undefined;
    // A stack is the one purple dashed edge: the pull request below is the one above's base (B27), in the upper node's own
    // repository, since another repository's `#12` is not it (PRD mission-multi-repo B-27).
    if (from && to && to.base_pr != null && from.prs.some((pr) => pr.number === to.base_pr && (pr.repo ?? nodeRepo(from)) === nodeRepo(to))) return { tone: "text-mission-review", dashed: true, dimmed, label };
    // A line from a node at work is lit only while the mission is open and someone moves the node; a cancelled mission's work, and a stopped node's, stopped.
    if (from && from.status === "working" && missionOpen(mission) && nodePace(mission, from) !== "stopped") return { tone: "text-mission-working", dimmed, label };
    return { tone: "text-border", dimmed, label };
  };
  // A defect a later node found is a red dashed edge back to the node it opened, until its line passes (B21).
  const overlay: OverlayEdge[] = defects.map((edge) => ({ ...edge, look: { tone: "text-mission-failed", dashed: true, dimmed: away(edge) } }));
  return (
    <DependencyGraphView
      graph={graph}
      idOf={(card) => card.key}
      flow={flow}
      gaps={{ layers: "--size-mission-layer-gap", nodes: size === "phone" ? "--spacing-sm" : "--size-mission-node-gap" }}
      across={size === "phone" ? PHONE_ACROSS : undefined}
      edgeLook={edgeLook}
      overlay={overlay}
      draw={(card) =>
        card.node ? (
          <div key={card.key}>{drawNode(card.node, selected === card.key, lit !== null && !lit.has(card.key), () => onSelect(card.key))}</div>
        ) : (
          <div key={card.key} data-dependency-node={REPORT}>{report?.(lit !== null && !lit.has(REPORT))}</div>
        )
      }
    />
  );
}
