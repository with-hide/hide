import { cva, type VariantProps } from "class-variance-authority";
import { Slot } from "radix-ui";
import type { ComponentProps } from "react";
import { cn } from "../../lib/utils";
import { PRESS_DIM, PRESS_FADE } from "./press";

// shadcn Button on hide tokens; the gallery's Button section draws each
// variant and size under the same names (docs/DESIGN_GUIDE.md, Which part).
// `text` and `text-link` are actions that read as words in a row or a line of
// copy; with `size="inline"` they take the surrounding text's size and height. `row-action` is
// an icon action inside a row that lights on hover itself, so it lights one
// step further (secondary over the row's accent) and stays lit while its menu
// is open. `secondary` is a see-through fill with a hairline edge; its hover lays
// the accent over that fill (`fill-hovered`). `practice` is the practice window's own start, in its amber, so the
// practice reads as one place apart from Hide's lime. `tint` is a primary
// action in a small surface that is not a screen or a dialog, such as a
// corner notice: the accent's light fill and the accent as its words, so it
// stands out without the full lime a screen's one primary action has. `strong`
// is the send of a sheet the terminal lies under: the text colour as its fill, the one filled button there and no lime. `ask`
// is the primary action of a card on the ask surface (`border-warning/50
// bg-warning/10`), in the colour the sidebar's 내 차례 rows ask with. Under a finger every variant answers at once (`press.ts`).
const buttonVariants = cva(
  `inline-flex shrink-0 items-center justify-center gap-xs whitespace-nowrap rounded-sm font-medium outline-none transition-colors focus-visible:ring-1 focus-visible:ring-ring focus-visible:ring-offset-1 focus-visible:ring-offset-background disabled:pointer-events-none disabled:opacity-(--opacity-disabled) aria-invalid:ring-1 aria-invalid:ring-destructive [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-(--size-icon) ${PRESS_FADE}`,
  {
    variants: {
      variant: {
        default: `bg-primary text-primary-foreground hover:bg-primary/90 ${PRESS_DIM}`,
        destructive: `bg-destructive text-destructive-foreground hover:bg-destructive/90 ${PRESS_DIM}`,
        outline: `border border-border bg-background text-foreground hover:bg-accent hover:text-accent-foreground ${PRESS_DIM}`,
        secondary: `border border-hairline bg-secondary text-secondary-foreground hover:fill-hovered ${PRESS_DIM}`,
        ghost: "text-subtle-foreground hover:bg-accent hover:text-accent-foreground press:bg-accent press:text-accent-foreground",
        link: `text-primary underline-offset-4 hover:underline ${PRESS_DIM}`,
        text: `font-normal text-subtle-foreground hover:text-foreground ${PRESS_DIM}`,
        "text-link": `font-normal text-subtle-foreground underline-offset-4 hover:text-foreground hover:underline ${PRESS_DIM}`,
        "row-action": "font-normal text-muted-foreground hover:bg-secondary hover:text-foreground data-[state=open]:bg-secondary press:bg-secondary press:text-foreground",
        practice: `font-semibold bg-practice-accent text-practice-ink hover:bg-practice-accent-strong ${PRESS_DIM}`,
        tint: `bg-selected text-primary hover:bg-primary/20 ${PRESS_DIM}`,
        strong: `bg-foreground text-background hover:bg-foreground/90 ${PRESS_DIM}`,
        ask: `bg-warning text-status-foreground hover:bg-warning/90 ${PRESS_DIM}`,
      },
      size: {
        default: "h-(--size-control) px-md text-body",
        sm: "h-(--size-control-sm) px-sm text-body",
        lg: "h-(--size-control-lg) px-lg text-body",
        icon: "size-(--size-control) text-body",
        "icon-sm": "size-(--size-control-sm) text-body",
        "icon-xs": "rounded-xs p-xxs text-body [&_svg:not([class*='size-'])]:size-(--size-icon-sm)",
        // A word action sits in a line of text: it keeps that text's size and
        // line height, and its ring hugs it.
        inline: "h-auto rounded-xs p-0 focus-visible:ring-offset-0",
      },
    },
    defaultVariants: { variant: "default", size: "default" },
  },
);

function Button({
  className,
  variant,
  size,
  asChild = false,
  type,
  ...props
}: ComponentProps<"button"> & VariantProps<typeof buttonVariants> & { asChild?: boolean }) {
  const Comp = asChild ? Slot.Root : "button";
  return (
    <Comp
      data-slot="button"
      data-variant={variant ?? "default"}
      data-size={size ?? "default"}
      type={asChild ? type : (type ?? "button")}
      className={cn(buttonVariants({ variant, size, className }))}
      {...props}
    />
  );
}

export { Button, buttonVariants };
