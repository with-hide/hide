import { cn } from "../lib/utils";

const CENTER = 8;
const RADIUS = 6;
const STROKE = 2;

/**
 * A ring filled clockwise from the top by a share in percent, in the colour of the text around it: a session's context
 * beside its box (`ContextMeter`) and an agent's usage at the head of the phone's list (`UsageRings`). It is decorative;
 * its caller says the share. `track` is the unfilled ring's own colour, which is the text's, dimmed, without one.
 */
export function GaugeRing({ percent, track = "stroke-current opacity-(--opacity-quiet-mark)", className }: { percent: number; track?: string; className?: string }) {
  const share = Math.min(Math.max(percent, 0), 100);
  return (
    <svg viewBox={`0 0 ${CENTER * 2} ${CENTER * 2}`} className={cn("size-(--size-icon) -rotate-90", className)} aria-hidden="true">
      <circle cx={CENTER} cy={CENTER} r={RADIUS} fill="none" strokeWidth={STROKE} className={track} />
      <circle cx={CENTER} cy={CENTER} r={RADIUS} fill="none" strokeWidth={STROKE} pathLength={100} strokeDasharray={`${share} 100`} className="stroke-current" data-gauge-fill={share} />
    </svg>
  );
}
