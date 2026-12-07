import { useId, type CSSProperties } from "react";
import { FIGURE_FRAMES, FIGURE_GRID, type FigureMotion } from "../pixelFigure";
import { cn } from "../lib/utils";

/** Each motion's whole cycle of frames, a motion token in seconds. */
const CYCLE: Record<FigureMotion, string> = {
  idle: "calc(var(--motion-bot-figure-idle) * 1s)",
  working: "calc(var(--motion-bot-figure-working) * 1s)",
  asking: "calc(var(--motion-bot-figure-asking) * 1s)",
};

/** The grid with a cell's margin round it, so the glow is not cut at the edge. */
const VIEW = `-1.5 -1.5 ${FIGURE_GRID + 3} ${FIGURE_GRID + 3}`;

/**
 * One motion's frames, stacked: each frame shows for its share of the cycle and hides for the rest, all in CSS
 * (`pixel-frame-2`, `pixel-frame-4` in `web/src/index.css`), so a figure runs no timer of its own; where motion is
 * reduced only the first frame stands.
 */
function Frames({ motion }: { motion: FigureMotion }) {
  const frames = FIGURE_FRAMES[motion];
  return (
    <>
      {frames.map((path, index) => (
        <path
          key={index}
          d={path}
          className="pixel-frame"
          data-pixel-frame={index}
          style={{
            animationName: `pixel-frame-${frames.length}`,
            animationDuration: CYCLE[motion],
            animationDelay: `calc(${CYCLE[motion]} * -${((frames.length - index) % frames.length) / frames.length})`,
          } as CSSProperties}
        />
      ))}
    </>
  );
}

/** The glow: the figure blurred twice under itself, in its own colour, sized in grid cells so it scales with the face. */
function Glow({ id }: { id: string }) {
  return (
    <defs>
      <filter id={id} x="-30%" y="-30%" width="160%" height="160%">
        <feGaussianBlur stdDeviation="0.55" result="near" />
        <feGaussianBlur in="SourceGraphic" stdDeviation="1.3" result="far" />
        <feMerge>
          <feMergeNode in="far" />
          <feMergeNode in="near" />
          <feMergeNode in="SourceGraphic" />
        </feMerge>
      </filter>
    </defs>
  );
}

function useGlowId(): string {
  return `pixel-glow-${useId().replace(/[^a-zA-Z0-9_-]/g, "")}`;
}

/**
 * A pixel stick figure in the current text colour, glowing (operator 2026-12-08): a bot's face draws it on the face's
 * black ground (`BotFace`), and its motion says what the bot does. Decorative.
 */
export function PixelFigure({ motion = "idle", className }: { motion?: FigureMotion; className?: string }) {
  const glow = useGlowId();
  return (
    <svg aria-hidden="true" viewBox={VIEW} shapeRendering="crispEdges" className={cn("block size-full overflow-visible", className)} data-pixel-figure={motion}>
      <Glow id={glow} />
      <g fill="currentColor" filter={`url(#${glow})`}>
        <Frames motion={motion} />
      </g>
    </svg>
  );
}

/**
 * The terminal's pet (operator 2026-12-08): the figure walking along a line and back, resting at each end, in CSS alone
 * (`terminal-pet-*` in `web/src/index.css`). `span` is how far it walks and `trip` how long one way and back takes, both
 * CSS lengths the caller measured; where motion is reduced it stands at the start. Decorative, and it takes no pointer.
 */
export function PixelPet({ span, trip, className, style }: { span: string; trip: string; className?: string; style?: CSSProperties }) {
  const glow = useGlowId();
  return (
    <span aria-hidden="true" className={cn("terminal-pet pointer-events-none absolute left-0 flex", className)}
      style={{ ...style, "--pet-span": span, "--pet-trip": trip } as CSSProperties} data-terminal-pet="true">
      <svg viewBox={VIEW} shapeRendering="crispEdges" className="block size-full overflow-visible">
        <Glow id={glow} />
        <g fill="currentColor" filter={`url(#${glow})`}>
          <g className="terminal-pet-gait"><Frames motion="working" /></g>
          <g className="terminal-pet-rest"><Frames motion="idle" /></g>
        </g>
      </svg>
    </span>
  );
}
