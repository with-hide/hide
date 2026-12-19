import { cn } from "../lib/utils";

/**
 * One translucent veil over an inactive surface (`docs/DESIGN_GUIDE.md`,
 * `docs/UI_BEHAVIOR.md`): fades with `--motion-pane-veil` (off under reduced
 * motion), never blocks pointer input, and uses `--pane-veil` on workspace
 * panes and View areas or `--pane-veil-soft` on Hide Bot's room.
 */
export function FocusVeil({
  veiled,
  soft = false,
  className,
  ...attrs
}: {
  veiled: boolean;
  soft?: boolean;
  className?: string;
  [attr: `data-${string}`]: string | undefined;
}) {
  return (
    <div
      aria-hidden="true"
      {...attrs}
      className={cn(
        "pane-veil pointer-events-none absolute inset-0 z-10",
        soft ? "bg-pane-veil-soft" : "bg-pane-veil",
        veiled ? "opacity-100" : "opacity-0",
        className,
      )}
    />
  );
}
