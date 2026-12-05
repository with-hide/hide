import type { NodeLook, NodePace } from "../missions";
import { cn } from "../lib/utils";
import { MARK_RESTING, MarkCircle } from "./mark-shapes";
import { Hint } from "./ui/tooltip";

// A mission node's state as a mark of the same family as an agent's status
// mark (`StatusMark`, operator decision 2026-12-02), where no border says it:
// the node panel's head, the phone's step list and a plan's checklist. A map
// card and its hover draw none, since the card's border and surface say the
// state (operator decision 2026-12-04). One circle of the same
// size in every state, a change of state moving its colour and fill. A filled
// dot is a node someone moves or moved: in progress in the mission blue,
// which a mission keeps for work in progress where an agent's mark is grey
// (operator decision 2026-12-03), breathing while the node is worked
// (`NodePace`); done in the done colour, a failed verdict in the failed colour
// (PRD node-presets D-08), and the same blue dot held still and faint, as
// faint as the resting ring, while its worker rests on someone or sleeps, as an agent
// waiting on proven work is drawn (its label names the sleep, B1). A ring is a
// node no one works now: one no one moves because its worker stopped or is
// gone in the faint resting ring; waiting to start, an outside node still
// watching (its `↗` drawn beside its number on the card in every state),
// cancelled in the cancelled colour, dropped dimmed. What someone has to look
// at is the card's `!` tag, not a mark. Its hint and accessible name say
// the state word, which carries what the colours alone do not (PRD
// mission-map-git-criteria D-02, B26). A reduced-motion setting keeps the dot
// still.

/** `hint` false draws the mark alone, where its word stands beside it already (the phone's step list, D-58). */
/** `failed` draws a done node that ended on a failed verdict in the failed colour (PRD node-presets D-08). */
export function MissionNodeMark({ look, label, pace = null, failed = false, hint = true, className }: { look: NodeLook; label: string; pace?: NodePace | null; failed?: boolean; hint?: boolean; className?: string }) {
  const moves = look === "working" ? (pace ?? "working") : null;
  const drawn = failed && look === "done" ? FAILED : look === "working" ? PACES[pace ?? "working"] : LOOKS[look];
  const mark = (
    <span role="img" aria-label={label} data-node-mark={look} data-node-mark-pace={moves ?? undefined} data-node-mark-failed={(failed && look === "done") || undefined} className={cn("inline-flex size-(--size-agent-mark) shrink-0 items-center justify-center", className)}>
      <svg viewBox="0 0 12 12" className="size-full" aria-hidden="true">
        <MarkCircle filled={drawn.filled} working={moves === "working"} className={drawn.className} />
      </svg>
    </span>
  );
  return hint ? <Hint label={label}>{mark}</Hint> : mark;
}

type Drawn = { filled: boolean; className: string };

const FAILED: Drawn = { filled: true, className: "fill-mission-failed stroke-mission-failed" };

/** A mission's work in progress keeps the mission blue, unlike an agent's grey dot (operator decision 2026-12-03). */
const MISSION_WORKING = "fill-mission-working stroke-mission-working";

const PACES: Record<NodePace, Drawn> = {
  working: { filled: true, className: MISSION_WORKING },
  waiting: { filled: true, className: `${MISSION_WORKING} opacity-(--opacity-quiet-mark)` },
  stopped: { filled: false, className: MARK_RESTING },
};

const LOOKS: Record<Exclude<NodeLook, "working">, Drawn> = {
  done: { filled: true, className: "fill-mission-done stroke-mission-done" },
  waiting: { filled: false, className: "fill-muted-foreground stroke-muted-foreground" },
  external: { filled: false, className: "fill-muted-foreground stroke-muted-foreground" },
  cancelled: { filled: false, className: "fill-mission-cancelled stroke-mission-cancelled" },
  dropped: { filled: false, className: "fill-muted-foreground stroke-muted-foreground opacity-(--opacity-dimmed)" },
};
