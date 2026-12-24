import type { ComponentProps, ReactNode } from "react";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import type { NodeLook, NodePace } from "../missions";
import type { Mission, MissionNode } from "../snapshot";
import { Button } from "./ui/button";

/**
 * A card's border and surface by its look (B26): finished work a faint green surface inside its plain border, never a green border, in main or not.
 * The border and surface are the card's only state mark: it draws no dot before its title, which would say the same twice (operator decision 2026-12-04).
 */
const LOOK_CARD: Record<NodeLook, string> = {
  waiting: "border-dashed border-mission-waiting bg-transparent",
  working: "border-mission-working ring-2 ring-mission-working/20",
  done: "border-border bg-mission-done/10",
  external: "border-dotted border-mission-waiting bg-transparent",
  cancelled: "border-dashed border-mission-cancelled bg-transparent",
  dropped: "border-dashed border-border bg-transparent",
};

/**
 * A card in progress by its pace (operator decision 2026-11-13): worked, the
 * working border with its ring; resting on someone, the working border
 * alone; stopped or with no worker, a plain solid border in the stopped
 * colour, so nothing reads as worked while no one moves it.
 */
const PACE_CARD: Record<NodePace, string> = {
  working: LOOK_CARD.working,
  waiting: "border-mission-working",
  stopped: "border-mission-stopped",
};

/** A done node that ended on a failed verdict: the faint failed surface, the pair of done's faint green (PRD node-presets D-08, operator decision 2026-12-04). */
const FAILED_CARD = "border-border bg-mission-failed/10";

/** A card waiting on the operator wears 내 차례's card colour as a thick border and ring over its look, readable at the map's smallest zoom (PRD mission-node-simple B2); it carries no corner dot, since the border says it already. */
const ATTENTION_CARD = "border-2 border-mission-hold ring-4 ring-mission-hold/20";

/**
 * The same card frame, state, title and touch target on the desktop and phone; its rows stand one spacing token apart, carry no gaps of their own and all start at the card's left edge (PRD mission-destination D-51).
 * A waiting node's border is dotted while it waits and solid once met (option A, operator decision on with-hide/hide pull request 2848).
 * A `tab` stands on the card's top edge flush with its right side, outside the card like a folder's tab, the card's corner under it square, so it takes no width or height from the card; it stands above the map's edges, so a line that arrives from above passes behind it instead of over its words.
 * On the phone (`size="phone"`) it is the map's small card, three across any phone with room for the lines that pass them (`placeGraph`, `across`) and two touch targets tall, its words from its top and its title on two lines.
 * Its state reaches a screen reader through the name each map gives it, the state's word right after the title, and a test through `data-node-look`, `data-node-pace`, `data-node-failed` and `data-node-yours`.
 */
export function MissionGraphCard({ size, node, look, yours, selected = false, dimmed = false, pace = null, failed, mark, title, accessory, tab, children, ...props }: {
  size?: "phone";
  node: Pick<MissionNode, "key" | "title" | "kind" | "status" | "blocked">;
  look: NodeLook;
  yours: boolean;
  selected?: boolean;
  dimmed?: boolean;
  /** How a node in progress moves now (`nodePace`); null leaves it worked. */
  pace?: NodePace | null;
  /** A done node that ended on a failed verdict: its surface is the faint failed colour (PRD node-presets D-08). */
  failed?: boolean;
  /** A mark before the title, a waiting node's state (`WaitStateMark`), which the border cannot say (could not read, failed); no other card has one. */
  mark?: ReactNode;
  title?: ReactNode;
  accessory?: ReactNode;
  /** The device a worker runs on when away from the window (with-hide/hide-private docs/tasks-and-pr-list.md, A mission's map). */
  tab?: ReactNode;
  children?: ReactNode;
} & Omit<ComponentProps<typeof Button>, "children" | "title" | "node" | "size">) {
  return (
    <Button
      variant="ghost" size="inline"
      aria-pressed={selected}
      data-mission-node={node.key} data-node-status={node.status} data-node-look={look} data-node-pace={pace ?? undefined}
      data-node-blocked={node.blocked ?? undefined} data-node-yours={yours || undefined} data-node-failed={(failed && look === "done") || undefined} data-node-dimmed={dimmed || undefined}
      className={cn(
        "relative flex h-auto min-w-0 flex-col items-stretch gap-xs rounded-md border bg-card px-sm text-left font-normal text-foreground hover:text-foreground whitespace-normal outline-none transition-opacity hover:bg-accent focus-visible:ring-1 focus-visible:ring-ring",
        size === "phone" ? "w-[calc((100vw-2*var(--spacing-lg)-2*var(--spacing-sm)-var(--spacing-md))/3)] max-w-(--size-mission-node-phone) min-h-[calc(2*var(--size-touch-target))] justify-start py-sm" : "w-(--size-mission-node) min-h-(--size-touch-target) py-xs",
        yours ? ATTENTION_CARD : look === "working" && pace ? PACE_CARD[pace] : failed && look === "done" ? FAILED_CARD : LOOK_CARD[look], node.kind === "wait" && node.status !== "done" && "border-dotted",
        tab && "rounded-tr-none", selected && "outline-2 outline-offset-2 outline-primary", dimmed && "opacity-(--opacity-dimmed)",
      )}
      {...props}
    >
      {tab ? <span className="absolute -right-px bottom-full z-10 flex min-w-0 max-w-[calc(var(--size-mission-node)/2)]" data-node-tab="true">{tab}</span> : null}
      <span className="flex min-w-0 items-center gap-xs" data-node-head="true">
        {mark}
        {title ?? <span className={cn("min-w-0 flex-1 truncate text-body font-semibold", (look === "external" || look === "cancelled" || look === "waiting") && "text-muted-foreground", look === "dropped" && "text-muted-foreground line-through")}>{node.title}</span>}
        {accessory}
      </span>
      {children}
    </Button>
  );
}

export function MissionGraphReport({ status, note, look, dimmed = false }: { status: Mission["status"]; note: string; look: NodeLook; dimmed?: boolean }) {
  const { t } = useInterfaceTranslation();
  return (
    <div data-mission-report={status} className={cn("flex w-(--size-mission-node) items-center justify-center gap-xs rounded-xl border px-md py-sm transition-opacity", LOOK_CARD[look], dimmed && "opacity-(--opacity-dimmed)")}>
      <span className="text-body font-semibold">{t("mission.report")}</span>
      <span className="text-caption text-muted-foreground">{note}</span>
    </div>
  );
}
