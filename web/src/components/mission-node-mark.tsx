import type { NodeLook, NodePace } from "../missions";
import { cn } from "../lib/utils";
import { MarkDot, MarkGlow, MarkRing } from "./mark-shapes";
import { Hint } from "./ui/tooltip";

// A mission card's state as a mark of the same family as an agent's status
// mark (`StatusMark`, operator decision 2026-12-02): one mark of the same size
// in every state. A filled dot is a node someone moves or moved: in progress
// in the working colour, with the working dot's soft light while the node is
// worked (`NodePace`); done in the done colour, a failed verdict in the failed
// colour (PRD node-presets D-08), and a node no one moves because its worker
// stopped or is gone in the stopped grey. A hollow ring is a node no one works
// now: in the working colour while its worker rests on someone or sleeps, as
// an agent waiting on proven work is drawn (its label names the sleep, B1);
// waiting to start, an outside node still watching (its `↗` drawn beside its
// number on the card in every state), cancelled in the cancelled colour,
// dropped dimmed. What someone has to look at is the card's `!` tag, not a
// mark. The hover and the accessible name say the state word, which carries
// what the colours alone do not (PRD mission-map-git-criteria D-02, B26). A
// reduced-motion setting leaves the light out.

/** `hint` false draws the mark alone, where its word stands beside it already (the card's hover, D-58). */
/** `failed` draws a done node that ended on a failed verdict in the failed colour (PRD node-presets D-08). */
export function MissionNodeMark({ look, label, pace = null, failed = false, hint = true, className }: { look: NodeLook; label: string; pace?: NodePace | null; failed?: boolean; hint?: boolean; className?: string }) {
  const moves = look === "working" ? (pace ?? "working") : null;
  const mark = (
    <span role="img" aria-label={label} data-node-mark={look} data-node-mark-pace={moves ?? undefined} data-node-mark-failed={(failed && look === "done") || undefined} className={cn("inline-flex size-(--size-agent-mark) shrink-0 items-center justify-center", className)}>
      <svg viewBox="0 0 12 12" className={cn("size-full", moves === "working" && "overflow-visible")} aria-hidden="true">
        {failed && look === "done" ? <MarkDot className="fill-mission-failed" /> : look === "working" ? <Worked pace={moves ?? "working"} /> : <Shape look={look} />}
      </svg>
    </span>
  );
  return hint ? <Hint label={label}>{mark}</Hint> : mark;
}

function Worked({ pace }: { pace: NodePace }) {
  switch (pace) {
    case "working":
      return <><MarkGlow className="fill-mission-working" /><MarkDot className="fill-mission-working" /></>;
    case "waiting":
      return <MarkRing className="stroke-mission-working" />;
    case "stopped":
      return <MarkDot className="fill-mission-stopped" />;
  }
}

function Shape({ look }: { look: Exclude<NodeLook, "working"> }) {
  switch (look) {
    case "done":
      return <MarkDot className="fill-mission-done" />;
    case "waiting":
    case "external":
      return <MarkRing className="stroke-muted-foreground" />;
    case "cancelled":
      return <MarkRing className="stroke-mission-cancelled" />;
    case "dropped":
      return <MarkRing className="stroke-muted-foreground opacity-(--opacity-dimmed)" />;
  }
}
