import type { ComponentPropsWithoutRef } from "react";
import { cn } from "../../lib/utils";

/**
 * The system's color swatch, for a field that takes one `#rrggbb`. Screens
 * draw it through this part so no raw `<input>` stands outside `components/ui`.
 */
export function ColorPicker({ className, ...props }: Omit<ComponentPropsWithoutRef<"input">, "type">) {
  return (
    <input
      type="color"
      data-slot="color-picker"
      className={cn(
        "h-(--size-control-sm) w-(--size-control-lg) cursor-pointer rounded-sm border border-input bg-transparent p-xxs outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:cursor-not-allowed disabled:opacity-(--opacity-disabled)",
        className,
      )}
      {...props}
    />
  );
}
