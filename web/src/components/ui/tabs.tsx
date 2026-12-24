import { Tabs as TabsPrimitive } from "radix-ui";
import type { ComponentProps } from "react";
import { cn } from "../../lib/utils";

function Tabs({ className, ...props }: ComponentProps<typeof TabsPrimitive.Root>) {
  return <TabsPrimitive.Root data-slot="tabs" className={cn("flex flex-col gap-sm", className)} {...props} />;
}

// A segmented track is a faint wash of the text colour, so it reads on any
// surface under it, and its chosen segment is lifted on the raised surface.
// `variant="nav"` is a settings sheet's list of sections: no track, the
// chosen section is filled as a row is, and its focus ring is drawn inside the
// row, as a row's is, since the list scrolls and cuts a ring drawn outside it.
// `variant="underline"` is a page's
// tabs over a divider: the chosen tab is its primary underline alone, never a
// fill, and a tab under the pointer shows a faint grey one. `variant="folder"`
// is a panel's tabs over its divider (Hide Bot's thread, Doop ThreadTab): the
// chosen tab is raised onto the panel's ground below, its border meeting the
// divider, and the others are muted words. `variant="chip"` is a panel's named tabs
// over its head's line (a bot room's panel, Doop RoomPanelTabs): no track, each
// tab a control-high chip of muted words, the chosen one on the card's ground in
// the border's edge.
function TabsList({ className, variant = "segmented", ...props }: ComponentProps<typeof TabsPrimitive.List> & { variant?: "segmented" | "nav" | "underline" | "folder" | "chip" }) {
  return <TabsPrimitive.List data-slot="tabs-list" data-variant={variant} className={cn("group/tabs inline-flex w-fit items-center gap-xxs rounded-sm p-xxs", variant === "segmented" && "bg-secondary", variant === "folder" && "items-end rounded-none p-0", variant === "chip" && "p-0", className)} {...props} />;
}

function TabsTrigger({ className, ...props }: ComponentProps<typeof TabsPrimitive.Trigger>) {
  return (
    <TabsPrimitive.Trigger
      data-slot="tabs-trigger"
      className={cn(
        "inline-flex h-(--size-control-sm) items-center justify-center gap-xs whitespace-nowrap rounded-xs px-sm text-body font-medium text-subtle-foreground outline-none transition-colors hover:text-foreground focus-visible:ring-1 focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-(--opacity-disabled) data-[state=active]:text-foreground group-data-[variant=nav]/tabs:data-[state=active]:bg-secondary group-data-[variant=nav]/tabs:focus-visible:ring-inset group-data-[variant=segmented]/tabs:data-[state=active]:segment-on group-data-[variant=underline]/tabs:h-auto group-data-[variant=underline]/tabs:rounded-none group-data-[variant=underline]/tabs:border-b-2 group-data-[variant=underline]/tabs:border-transparent group-data-[variant=underline]/tabs:data-[state=inactive]:hover:border-foreground/20 group-data-[variant=underline]/tabs:data-[state=active]:border-primary group-data-[variant=folder]/tabs:-mb-px group-data-[variant=folder]/tabs:h-(--size-tab-strip) group-data-[variant=folder]/tabs:rounded-b-none group-data-[variant=folder]/tabs:rounded-t-md group-data-[variant=folder]/tabs:border group-data-[variant=folder]/tabs:border-b-0 group-data-[variant=folder]/tabs:border-transparent group-data-[variant=folder]/tabs:px-md group-data-[variant=folder]/tabs:text-caption group-data-[variant=folder]/tabs:text-muted-foreground group-data-[variant=folder]/tabs:data-[state=active]:border-border group-data-[variant=folder]/tabs:data-[state=active]:bg-background group-data-[variant=folder]/tabs:data-[state=active]:text-foreground group-data-[variant=chip]/tabs:h-(--size-control) group-data-[variant=chip]/tabs:rounded-md group-data-[variant=chip]/tabs:text-muted-foreground group-data-[variant=chip]/tabs:data-[state=active]:bg-card group-data-[variant=chip]/tabs:data-[state=active]:text-foreground group-data-[variant=chip]/tabs:data-[state=active]:inset-ring group-data-[variant=chip]/tabs:data-[state=active]:inset-ring-border [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-(--size-icon)",
        className,
      )}
      {...props}
    />
  );
}

function TabsContent({ className, ...props }: ComponentProps<typeof TabsPrimitive.Content>) {
  return <TabsPrimitive.Content data-slot="tabs-content" className={cn("flex-1 outline-none", className)} {...props} />;
}

export { Tabs, TabsList, TabsTrigger, TabsContent };
