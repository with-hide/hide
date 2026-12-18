import type { ComponentProps, ReactNode } from "react";
import { cn } from "../../lib/utils";

/**
 * A text field. `mono` is for machine text (paths, aliases, branches); prose such as a purpose or a label keeps the interface face, which keeps Korean readable.
 * `start` is a mark inside the field before the text (a search glass); `end` is a small control inside it after the text, such as an
 * `icon-xs` Button that picks a folder; the field keeps its own width and the text stays clear of both. `look="sunken"` draws it on the
 * light `--secondary` fill with no edge until focus, for a list's search that sits over its rows (a bot room's `스레드 찾기`, frame 11).
 */
function Input({ className, type, mono = false, look = "edged", start, end, ...props }: ComponentProps<"input"> & { mono?: boolean; look?: "edged" | "sunken"; start?: ReactNode; end?: ReactNode }) {
  const field = (
    <input
      type={type}
      data-slot="input"
      className={cn(
        "h-(--size-control) w-full min-w-0 rounded-sm border border-input bg-background px-sm text-body text-foreground outline-none transition-colors selection:bg-primary selection:text-primary-foreground placeholder:text-muted-foreground focus-visible:border-ring focus-visible:ring-1 focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-(--opacity-disabled) aria-invalid:border-destructive aria-invalid:ring-destructive",
        mono && "font-mono",
        look === "sunken" && "border-transparent bg-secondary",
        start != null && "pl-[calc(var(--spacing-sm)+var(--size-icon-sm)+var(--spacing-xs))]",
        end != null && "pr-[calc(var(--spacing-xs)+var(--size-control-sm))]",
        className,
      )}
      {...props}
    />
  );
  if (start == null && end == null) return field;
  return (
    <div data-slot="input-group" className="relative flex w-full min-w-0 items-center">
      {start != null ? (
        <span aria-hidden="true" className="pointer-events-none absolute left-sm flex text-muted-foreground [&_svg]:size-(--size-icon-sm)">
          {start}
        </span>
      ) : null}
      {field}
      {end != null ? <span className="absolute right-xxs flex items-center">{end}</span> : null}
    </div>
  );
}

export { Input };
