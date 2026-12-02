import type { NodeLook, NodePace } from "../missions";
import { cn } from "../lib/utils";
import { Hint } from "./ui/tooltip";

// A mission card's state as a mark of the same family as an agent's status
// mark (`StatusMark`, operator decision 2026-12-02): one dot of the same size
// in every state. A filled dot is a node someone moved: in progress in the
// working colour, fading and coming back while the node is worked and
// standing still while its worker rests on someone or sleeps (`NodePace`,
// its label names the sleep, B1); done in the done colour, a failed verdict
// in the failed colour (PRD node-presets D-08), and a node no one moves
// because its worker stopped or is gone in the stopped grey. A hollow ring is
// a node no one has moved: waiting to start, an outside node still watching
// (its `↗` drawn beside its number on the card in every state), cancelled in
// the cancelled colour, dropped dimmed. What someone has to look at is the
// card's `!` tag, not a mark. The hover and the accessible name say the state
// word, which carries what the colours alone do not (PRD
// mission-map-git-criteria D-02, B26). A reduced-motion setting holds the
// working dot still.

/** `hint` false draws the mark alone, where its word stands beside it already (the card's hover, D-58). */
/** `failed` draws a done node that ended on a failed verdict in the failed colour (PRD node-presets D-08). */
export function MissionNodeMark({ look, label, pace = null, failed = false, hint = true, className }: { look: NodeLook; label: string; pace?: NodePace | null; failed?: boolean; hint?: boolean; className?: string }) {
  const moves = look === "working" ? (pace ?? "working") : null;
  const mark = (
    <span role="img" aria-label={label} data-node-mark={look} data-node-mark-pace={moves ?? undefined} data-node-mark-failed={(failed && look === "done") || undefined} className={cn("inline-flex size-(--size-agent-mark) shrink-0 items-center justify-center", className)}>
      <svg viewBox="0 0 12 12" className={cn("size-full", moves === "working" && "motion-safe:animate-working-pulse")} aria-hidden="true">
        {failed && look === "done" ? <Dot tone="fill-mission-failed" /> : moves === "stopped" ? <Dot tone="fill-mission-stopped" /> : moves !== null ? <Dot tone="fill-mission-working" /> : <Shape look={look} />}
      </svg>
    </span>
  );
  return hint ? <Hint label={label}>{mark}</Hint> : mark;
}

/** The ring of a node no one has moved, an agent's quiet ring (`StatusMark`), and the dot that reaches its outer edge. */
const RING = 3.4;
const RING_STROKE = 1.3;
const DOT = RING + RING_STROKE / 2;

function Dot({ tone }: { tone: string }) {
  return <circle cx="6" cy="6" r={DOT} className={tone} />;
}

/** The hollow ring of a node no one has moved, its stroke inside the dot's edge as an agent's quiet ring is. */
function Ring({ tone }: { tone: string }) {
  return <circle cx="6" cy="6" r={RING} fill="none" strokeWidth={RING_STROKE} className={tone} />;
}

function Shape({ look }: { look: NodeLook }) {
  switch (look) {
    case "working":
      return <Dot tone="fill-mission-working" />;
    case "done":
      return <Dot tone="fill-mission-done" />;
    case "waiting":
    case "external":
      return <Ring tone="stroke-muted-foreground" />;
    case "cancelled":
      return <Ring tone="stroke-mission-cancelled" />;
    case "dropped":
      return <Ring tone="stroke-muted-foreground opacity-(--opacity-dimmed)" />;
  }
}
