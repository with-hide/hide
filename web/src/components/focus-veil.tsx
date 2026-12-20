import { cn } from "../lib/utils";

/**
 * One translucent veil over an inactive pane or View area (`docs/DESIGN_GUIDE.md`,
 * `docs/UI_BEHAVIOR.md`): fades with `--motion-pane-veil` (off under reduced
 * motion) and never blocks pointer input.
 */
export function FocusVeil({
  veiled,
  className,
  ...attrs
}: {
  veiled: boolean;
  className?: string;
  [attr: `data-${string}`]: string | undefined;
}) {
  return (
    <div
      aria-hidden="true"
      {...attrs}
      className={cn(
        "pane-veil pointer-events-none absolute inset-0 z-10 bg-pane-veil",
        veiled ? "opacity-100" : "opacity-0",
        className,
      )}
    />
  );
}

/**
 * The keyboard pane's ring when the operator arrives at it from the sidebar, Ctrl+Tab, a list or a link while other
 * panes share the screen (`docs/ui-behavior/areas.md`, operator decision 2026-12-20): drawn at once in the primary
 * colour and faded out over `--motion-pane-arrive`, once, then gone (`onEnd`). `press` restarts it for a later arrival.
 */
export function PaneArriveRing({ press, onEnd }: { press: number; onEnd: () => void }) {
  return <div key={press} aria-hidden="true" className="pointer-events-none absolute inset-0 z-20 animate-pane-arrive rounded-lg border-2 border-primary" data-pane-arrive="true" onAnimationEnd={onEnd} />;
}
