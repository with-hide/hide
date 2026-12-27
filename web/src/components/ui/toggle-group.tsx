import { cva, type VariantProps } from "class-variance-authority";
import { Toggle as TogglePrimitive, ToggleGroup as ToggleGroupPrimitive } from "radix-ui";
import type { ComponentProps } from "react";
import { cn } from "../../lib/utils";
import { PRESS_DIM, PRESS_FADE } from "./press";

// A segmented choice: one value of a few, each shown at once (Layout, Working
// region, Provider, Theme). Radix gives it roving focus and arrow keys.
// `variant="pill"` draws the same choice as loose rounded chips that wrap, for
// a filter over a list whose options vary in number. `variant="chip"` is the
// same chips with the picked one in the light fill and an edge rather than the
// solid foreground, for a filter that stands beside a screen's one primary
// button, which keeps the only strong colour (Add a project's sources).
// `variant="tint"` draws calm tinted filter chips (`bg-secondary` at rest,
// `bg-selected text-primary` when active), shared by Overview's PR chips
// (`ToggleGroup`) and single-chip toggles (`ToggleChip`, e.g. `PR 있는 것`).
// `variant="soft"` is loose chips on the quiet fill with the picked one
// stronger, in one row that scrolls sideways, and `size="touch"` a finger's
// height (the phone's agents and efforts).
// `variant="swatch"` with `size="swatch"` draws a choice that is a picture or a
// colour (a bot's face and tile colour), the picked one ringed in the focus lime.
const toggleVariants = cva(
  "inline-flex items-center justify-center gap-xs whitespace-nowrap text-body font-medium text-subtle-foreground outline-none transition-colors hover:text-foreground focus-visible:ring-1 focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-(--opacity-disabled) [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-(--size-icon)",
  {
    variants: {
      variant: {
        segmented: "rounded-xs data-[state=on]:segment-on",
        pill: "rounded-full border border-border hover:border-muted-foreground data-[state=on]:border-foreground data-[state=on]:bg-foreground data-[state=on]:text-background",
        chip: "rounded-full border border-border hover:border-muted-foreground data-[state=on]:border-foreground data-[state=on]:bg-secondary data-[state=on]:text-foreground",
        tint: "rounded-full border border-hairline bg-secondary text-subtle-foreground hover:fill-hovered hover:text-foreground data-[state=on]:border-selected data-[state=on]:bg-selected data-[state=on]:text-primary",
        soft: "shrink-0 rounded-full bg-secondary data-[state=on]:fill-hovered data-[state=on]:text-foreground dark:data-[state=on]:bg-(--segment-on)",
        swatch: "rounded-md ring-offset-2 ring-offset-dialog hover:opacity-(--opacity-dimmed) data-[state=on]:ring-2 data-[state=on]:ring-primary data-[state=on]:hover:opacity-100",
      },
      size: {
        default: "h-(--size-control-sm) px-sm",
        sm: "h-(--size-badge-height) px-xs text-caption",
        xs: "h-auto px-xs py-px text-micro",
        touch: `h-(--size-touch-target) px-md text-title font-normal ${PRESS_FADE} ${PRESS_DIM}`,
        swatch: "h-auto p-0",
      },
    },
    defaultVariants: { variant: "segmented", size: "default" },
  },
);

function ToggleGroup({ className, variant = "segmented", ...props }: ComponentProps<typeof ToggleGroupPrimitive.Root> & { variant?: "segmented" | "pill" | "chip" | "tint" | "soft" | "swatch" }) {
  return (
    <ToggleGroupPrimitive.Root
      data-slot="toggle-group"
      className={cn("flex w-fit items-center", variant === "pill" || variant === "chip" || variant === "tint" || variant === "swatch" ? "flex-wrap gap-xs" : variant === "soft" ? "gap-sm" : "gap-xxs rounded-sm bg-secondary p-xxs", className)}
      {...props}
    />
  );
}

function ToggleGroupItem({ className, variant, size, ...props }: ComponentProps<typeof ToggleGroupPrimitive.Item> & VariantProps<typeof toggleVariants>) {
  return <ToggleGroupPrimitive.Item data-slot="toggle-group-item" className={cn(toggleVariants({ variant, size }), className)} {...props} />;
}

/** One standalone toggle chip sharing `toggleVariants` (default `tint`, `xs`) so single-chip filters match `ToggleGroup` chips. */
function ToggleChip({ className, variant = "tint", size = "xs", ...props }: ComponentProps<typeof TogglePrimitive.Root> & VariantProps<typeof toggleVariants>) {
  return <TogglePrimitive.Root data-slot="toggle-chip" className={cn(toggleVariants({ variant, size }), className)} {...props} />;
}

export { ToggleChip, ToggleGroup, ToggleGroupItem, toggleVariants };
