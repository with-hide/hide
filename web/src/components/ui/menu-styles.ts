// The surface and item classes the Dropdown Menu, Context Menu and Select
// share, so a menu reads the same wherever it opens. Its edge is
// --elevation-overlay's hairline ring, not a border; inside a modal the part
// adds `useFloatingSurface()` (floating-surface.tsx).
export const menuContent =
  "z-50 min-w-(--size-settings-control-w) overflow-y-auto overflow-x-hidden rounded-md bg-popover p-xxs text-body text-popover-foreground shadow-overlay outline-none";

// How tall a floating surface grows: up to 70% of the window, and never past
// the window's edge on the side it opened to (the room Radix measured there);
// what does not fit scrolls. The parts set it, so a caller sets no height.
export const menuHeight = "max-h-[min(var(--radix-dropdown-menu-content-available-height),70dvh)]";
export const popoverHeight = "max-h-[min(var(--radix-popover-content-available-height),70dvh)]";

export const menuItem =
  "relative flex cursor-default select-none items-center gap-sm rounded-xs px-sm py-xs text-body outline-none data-[disabled]:pointer-events-none data-[highlighted]:bg-accent data-[highlighted]:text-accent-foreground data-[disabled]:text-muted-foreground data-[variant=destructive]:text-destructive data-[inset]:pl-xl [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-(--size-icon) [&_svg:not([class*='text-'])]:text-muted-foreground";

export const menuLabel = "px-sm py-xs text-caption font-medium text-muted-foreground data-[inset]:pl-xl";

export const menuSeparator = "-mx-xxs my-xxs h-(--size-hairline) bg-hairline";

export const menuShortcut = "ml-auto text-caption tracking-widest text-muted-foreground";

// A choice whose chosen row ends in a check at its right, and the words a row
// ends in before it (an account's usage left): a Select's item, and a menu's
// radio item drawn as one (`indicator="check"`), so an agent picked from a bot
// box's bar reads as one picked from the start panel.
export const menuCheckRow = "w-full pr-xl";
export const menuCheckSlot = "pointer-events-none absolute right-sm flex size-(--size-icon) items-center justify-center";
export const menuTrailing = "ml-auto shrink-0 pl-md text-caption tabular-nums text-muted-foreground";
