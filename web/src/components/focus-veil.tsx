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
