import { cn } from "../lib/utils";

/**
 * The one circle every status mark is drawn as, in a 12-unit box: an agent's (`StatusMark`) and a mission node's
 * (`MissionNodeMark`). A ring is the quiet mark's, kept as it was (sidebar-quiet-mark-indent D-02), at
 * `--opacity-quiet-mark`, the one ring an agent draws (operator decision 2026-12-03); a dot is the same
 * ring filled, so it reaches the ring's outer edge and every mark is one size, about 8 px in the 12 px slot, scaling
 * with it (operator decision 2026-12-02). Because every state is this one circle, a change of state is its colour and
 * fill moving (`status-mark-circle`, `--motion-status-change`), never one shape swapped for another; `working` makes
 * the dot itself breathe (`animate-working-pulse`), which a reduced-motion setting leaves out (operator decision
 * 2026-12-03).
 */
/** The two colours an agent's mark and a mission node's mark share: work that runs, and rest with nothing running. */
export const MARK_WORKING = "fill-status-working stroke-status-working";
/** Waiting on work it started: the working dot held still, as faint as the resting ring (`--opacity-quiet-mark`), so no filled mark that asks for a look (done, to read) is mistaken for it (operator decisions 2026-12-03). */
export const MARK_WAITING = `${MARK_WORKING} opacity-(--opacity-quiet-mark)`;
export const MARK_RESTING = "fill-muted-foreground stroke-muted-foreground opacity-(--opacity-quiet-mark)";

const CENTER = 6;
const RING = 3.4;
const RING_STROKE = 1.3;

/** `fullSize` fits a badge's circle and stroke to the whole slot. Rows use the inset circle. */
export function MarkCircle({ filled, working = false, fullSize = false, className }: { filled: boolean; working?: boolean; fullSize?: boolean; className: string }) {
  return (
    <circle
      cx={CENTER}
      cy={CENTER}
      r={fullSize ? CENTER - RING_STROKE / 2 : RING}
      strokeWidth={RING_STROKE}
      fillOpacity={filled ? 1 : 0}
      data-mark-filled={filled ? "true" : "false"}
      className={cn("status-mark-circle", working && "motion-safe:animate-working-pulse", className)}
    />
  );
}
