import { Fragment, useEffect, useId, useLayoutEffect, useRef, useState, type ReactNode, type RefObject } from "react";
import { backPath, downPathAround, LAYOUT_TIMEOUT_MS, placeWithin, workerElk, type Box, type Flow, type GraphEdge, type LayerOrder, type NodeBox, type Placement } from "./dependencyLayout";
import { cn } from "./lib/utils";
import { useMeasuredPaths } from "./measuredPaths";
import type { LayeredGraph } from "./projectBoard";
import { useShellStore } from "./store";

/** How an edge is drawn: its colour class, dashed for a stack's edge, dimmed while a selection leaves it out, and the short words it carries at its middle (a mission edge's finish line). */
export type EdgeLook = { tone: string; dashed?: boolean; dimmed?: boolean; label?: string };

/** An edge drawn over the graph and kept out of its layout (a defect found later, drawn back up), with its own look. */
export type OverlayEdge = GraphEdge & { look: EdgeLook };

/** The gaps a graph keeps, as the token names that hold them: between layers, and between cards in a layer. */
export type GraphGaps = { layers: string; nodes: string };

const ACROSS_GAPS: GraphGaps = { layers: "--home-dependency-gap", nodes: "--spacing-xl" };

const NO_OVERLAY: readonly OverlayEdge[] = [];

/**
 * Nodes that wait on one another, drawn by what they wait on, left to right
 * or (`flow` down) top down: placed by the layout worker once every node is
 * measured, in plain layers until then or when the layout refuses the graph.
 * `across` keeps a graph with no more cards than that in any layer that many cards wide, and stands parts nothing joins under each
 * other rather than wider (`placeGraph`).
 * `overlay` edges are drawn from where the cards stand and never move them.
 */
export function DependencyGraphView<T>({ graph, draw, idOf, flow = "across", gaps = ACROSS_GAPS, edgeLook, overlay = NO_OVERLAY, order = "free", across }: { graph: LayeredGraph<T>; draw: (value: T) => ReactNode; idOf: (value: T) => string; flow?: Flow; gaps?: GraphGaps; edgeLook?: (edge: GraphEdge) => EdgeLook; overlay?: readonly OverlayEdge[]; order?: LayerOrder; across?: number }) {
  const box = useRef<HTMLDivElement>(null);
  const marker = `dependency-arrow-${useId()}`;
  const values = graph.layers.flat();
  const down = flow === "down";
  // What the layout depends on: the nodes, the edges and the way it runs, not the object a snapshot rebuilt.
  const structure = JSON.stringify([values.map(idOf), graph.edges.map((edge) => [edge.from, edge.to]), flow]);
  const placement = useDependencyPlacement(box, structure, flow, gaps, order, across);
  const places = placement ? values.map((value) => placement.nodes.get(idOf(value))) : [];
  const placed = placement !== null && places.every((place) => place !== undefined);
  const arrows = useMeasuredPaths(
    box,
    "[data-dependency-node]",
    (origin, at) =>
      placed
        ? []
        : graph.edges.flatMap((edge) => {
            const from = at("data-dependency-node", edge.from);
            const to = at("data-dependency-node", edge.to);
            if (!from || !to) return [];
            if (down) {
              const local = (rect: DOMRect): Box => ({ left: rect.left - origin.left, right: rect.right - origin.left, top: rect.top - origin.top, bottom: rect.bottom - origin.top });
              const cards = values.flatMap((value) => {
                const card = at("data-dependency-node", idOf(value));
                return card ? [local(card)] : [];
              });
              const gap = parseFloat(getComputedStyle(box.current!).getPropertyValue(gaps.nodes)) / 2 || 0;
              return [{ id: `${edge.from}>${edge.to}`, d: downPathAround(local(from), local(to), cards, gap) }];
            }
            const x1 = from.right - origin.left;
            const y1 = from.top + from.height / 2 - origin.top;
            const x2 = to.left - origin.left;
            const y2 = to.top + to.height / 2 - origin.top;
            const bend = (x2 - x1) / 2;
            return [{ id: `${edge.from}>${edge.to}`, d: `M ${x1} ${y1} C ${x1 + bend} ${y1}, ${x2 - bend} ${y2}, ${x2} ${y2}` }];
          }),
    [structure, placed, down],
  );
  const overlayKey = JSON.stringify(overlay.map((edge) => [edge.from, edge.to]));
  const back = useMeasuredPaths(
    box,
    "[data-dependency-node]",
    (origin, at) =>
      overlay.flatMap((edge) => {
        const from = at("data-dependency-node", edge.from);
        const to = at("data-dependency-node", edge.to);
        if (!from || !to) return [];
        const local = (rect: DOMRect): Box => ({ left: rect.left - origin.left, right: rect.right - origin.left, top: rect.top - origin.top, bottom: rect.bottom - origin.top });
        const gap = parseFloat(getComputedStyle(box.current!).getPropertyValue(gaps.nodes)) / 2 || 0;
        return [{ id: `${edge.from}~${edge.to}`, d: backPath(local(from), local(to), gap, flow) }];
      }),
    [overlayKey, structure, placement],
  );
  const lines = [...(placed ? placement.edges : arrows), ...back];
  const looks = new Map<string, EdgeLook | undefined>([...graph.edges.map((edge) => [`${edge.from}>${edge.to}`, edgeLook?.(edge)] as const), ...overlay.map((edge) => [`${edge.from}~${edge.to}`, edge.look] as const)]);
  const tones = [...new Set(["", ...[...looks.values()].map((look) => look?.tone ?? "")])];
  const svg = (
    <svg aria-hidden="true" className={cn("pointer-events-none absolute inset-0 size-full overflow-visible", !edgeLook && "text-warning")}>
      <defs>
        {tones.map((tone, index) => (
          // A marker takes its color from where it is defined, not from the edge that uses it, so each tone has its own.
          <marker key={tone} id={`${marker}-${index}`} viewBox="0 0 8 8" refX="7" refY="4" markerWidth="8" markerHeight="8" orient="auto-start-reverse" className={tone || undefined}>
            {down ? <path d="M 1 1.5 L 7 4 L 1 6.5 Z" fill="currentColor" /> : <path d="M 1 1 L 7 4 L 1 7" fill="none" stroke="currentColor" />}
          </marker>
        ))}
      </defs>
      {lines.map((arrow, index) => {
        const look = looks.get(arrow.id);
        const path = `${marker}-edge-${index}`;
        const tone = cn(look?.tone, look?.dimmed && "opacity-(--opacity-dimmed)");
        return (
          <Fragment key={arrow.id}>
            <path id={path} d={arrow.d} fill="none" stroke="currentColor" strokeWidth={1.5} strokeDasharray={look?.dashed ? "4 3" : undefined} className={tone} markerEnd={`url(#${marker}-${tones.indexOf(look?.tone ?? "")})`} data-dependency-edge={arrow.id} data-edge-dashed={look?.dashed || undefined} data-edge-dimmed={look?.dimmed || undefined} />
            {look?.label ? <EdgeLabel path={path} d={arrow.d} label={look.label} id={arrow.id} dimmed={look.dimmed} /> : null}
          </Fragment>
        );
      })}
    </svg>
  );
  if (placed) {
    return (
      <div ref={box} className="relative isolate" style={{ width: placement.width, height: placement.height }} data-dependency-graph="true" data-dependency-flow={flow} data-dependency-edges={graph.edges.length} data-dependency-layout="layered">
        {values.map((value, index) => (
          <div key={idOf(value)} className="absolute" style={{ left: places[index]!.x, top: places[index]!.y }} data-dependency-layer={places[index]!.layer}>
            {draw(value)}
          </div>
        ))}
        {svg}
      </div>
    );
  }
  return (
    <div ref={box} className={cn("relative isolate flex w-fit", down ? "flex-col items-center" : "items-start")} style={{ gap: `var(${gaps.layers})` }} data-dependency-graph="true" data-dependency-flow={flow} data-dependency-edges={graph.edges.length} data-dependency-layout="columns">
      {graph.layers.map((layer, index) => (
        <div key={index} className={cn("flex", down ? "flex-row items-start" : "flex-col")} style={{ gap: `var(${gaps.nodes})` }} data-dependency-layer={index}>
          {layer.map(draw)}
        </div>
      ))}
      {svg}
    </div>
  );
}

/** The gap between an edge and the words beside its middle, in px. */
const LABEL_GAP = 4;

/**
 * An edge's words, level, just above and right of its middle, clear of a
 * vertical edge and of a level one alike, in the muted text colour rather than the line's,
 * which is too faint to read words in. The middle is measured from the drawn
 * path; until it is (or where the browser cannot measure it), nothing shows.
 */
function EdgeLabel({ path, d, label, id, dimmed }: { path: string; d: string; label: string; id: string; dimmed?: boolean }) {
  const [at, setAt] = useState<{ x: number; y: number } | null>(null);
  useLayoutEffect(() => {
    const drawn = document.getElementById(path) as SVGPathElement | null;
    if (!drawn || typeof drawn.getTotalLength !== "function") return;
    const middle = drawn.getPointAtLength(drawn.getTotalLength() / 2);
    setAt({ x: middle.x, y: middle.y });
  }, [path, d]);
  return (
    <text x={(at?.x ?? 0) + LABEL_GAP} y={(at?.y ?? 0) - LABEL_GAP} visibility={at ? undefined : "hidden"} className={cn("fill-current text-micro text-muted-foreground", dimmed && "opacity-(--opacity-dimmed)")} data-edge-label={id}>
      {label}
    </text>
  );
}

/**
 * Measures the drawn cards and asks the layout worker where they go, again
 * only when the graph's nodes or edges change or a card changes size: a
 * snapshot that rebuilds the same graph keeps the placement it has. A
 * structure the layout refused stays in columns without asking again, and
 * the reason goes to the diagnostic log once.
 */
function useDependencyPlacement(box: RefObject<HTMLDivElement | null>, structure: string, flow: Flow, gaps: GraphGaps, order: LayerOrder, across: number | undefined): Placement | null {
  const [placed, setPlaced] = useState<{ key: string; placement: Placement } | null>(null);
  const [measured, setMeasured] = useState<{ key: string; nodes: NodeBox[] } | null>(null);
  // The one structure the layout refused; another structure clears it.
  const refused = useRef<string | null>(null);
  const layout = placed?.key.startsWith(`${structure}|`) ? "layered" : "columns";
  useLayoutEffect(() => {
    const root = box.current;
    if (!root) return;
    const measure = () => {
      const nodes = [...root.querySelectorAll<HTMLElement>("[data-dependency-node]")].map((node) => ({ id: node.dataset.dependencyNode ?? "", width: node.offsetWidth, height: node.offsetHeight }));
      const key = `${structure}|${nodes.map((node) => `${node.width}x${node.height}`).join(",")}`;
      setMeasured((current) => (current?.key === key ? current : { key, nodes }));
    };
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(measure);
    for (const node of root.querySelectorAll("[data-dependency-node]")) observer.observe(node);
    return () => observer.disconnect();
  }, [structure, layout]);
  useEffect(() => {
    if (!measured || !measured.key.startsWith(`${structure}|`) || measured.nodes.length === 0) return;
    if (placed?.key === measured.key || refused.current === structure) return;
    const [, pairs] = JSON.parse(structure) as [string[], [string, string][]];
    const edges: GraphEdge[] = pairs.map(([from, to]) => ({ from, to }));
    const root = box.current;
    if (!root) return;
    // The same gaps the plain layers keep: between layers, and between cards in one.
    const style = getComputedStyle(root);
    const spacing = { betweenLayers: parseFloat(style.getPropertyValue(gaps.layers)), betweenNodes: parseFloat(style.getPropertyValue(gaps.nodes)) };
    let current = true;
    workerElk()
      .then((elk) => {
        if (!Number.isFinite(spacing.betweenLayers) || !Number.isFinite(spacing.betweenNodes)) throw new Error("the graph's spacing tokens are not set");
        return placeWithin(elk, measured.nodes, edges, spacing, LAYOUT_TIMEOUT_MS, flow, order, across);
      })
      .then(
        (placement) => {
          if (current) setPlaced({ key: measured.key, placement });
        },
        (error: unknown) => {
          if (!current) return;
          refused.current = structure;
          useShellStore.getState().noteDiagnostic(`dependency graph stays in columns: ${error instanceof Error ? error.message : String(error)}`);
        },
      );
    return () => {
      current = false;
    };
  }, [measured, structure, flow, gaps.layers, gaps.nodes, order, across]);
  return placed?.key.startsWith(`${structure}|`) ? placed.placement : null;
}
