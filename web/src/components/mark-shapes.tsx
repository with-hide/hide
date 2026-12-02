import { cn } from "../lib/utils";

/**
 * The two shapes every status mark is drawn from, in a 12-unit box: an agent's (`StatusMark`) and a mission node's
 * (`MissionNodeMark`). The ring is the quiet mark's, kept as it was (sidebar-quiet-mark-indent D-02), and the dot reaches
 * its outer edge, so every mark is one size, about 8 px in the 12 px slot, and scales with it (operator decision 2026-12-02).
 */
const RING = 3.4;
const RING_STROKE = 1.3;

/** The outer edge every mark reaches. */
export const MARK_EDGE = RING + RING_STROKE / 2;

export function MarkDot({ className }: { className: string }) {
  return <circle cx="6" cy="6" r={MARK_EDGE} className={className} />;
}

/**
 * The working dot's light: the dot's own disc behind it, blurred, spreading out and fading (`animate-working-glow`).
 * Unseen under a reduced-motion setting, and never takes a press as it spreads past the slot.
 */
export function MarkGlow({ className }: { className: string }) {
  return <circle cx="6" cy="6" r={MARK_EDGE} className={cn("pointer-events-none origin-center opacity-0 blur-(--blur-working-glow) [transform-box:fill-box] motion-safe:animate-working-glow", className)} />;
}

export function MarkRing({ className }: { className: string }) {
  return <circle cx="6" cy="6" r={RING} fill="none" strokeWidth={RING_STROKE} className={className} />;
}
