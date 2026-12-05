// A device's icon in its small rounded tile, the one mark every device list
// leads a row with: the phone's computer picker and Settings › Devices on the
// desktop draw the same tile.

import type { LucideIcon } from "lucide-react";
import { cn } from "../lib/utils";

/**
 * A device's icon in its small rounded tile, or the letters the desktop's device rail draws for it (`tileMonogram`, `HM` for
 * `hoyeon의 MacBook Pro`); `compact` is a size smaller, for a device reached through another (the phone's SSH rows) and the phone's
 * device list. `lit` rings the tile in the accent, for the computer a picture is about (which side opens which, Add device ›
 * Hide가 있는 컴퓨터).
 */
export function DeviceTile({ icon: Icon, letters, compact = false, lit = false }: { icon?: LucideIcon; letters?: string; compact?: boolean; lit?: boolean }) {
  return <span aria-hidden="true" className={cn("flex shrink-0 items-center justify-center rounded-sm bg-secondary text-subtle-foreground", compact ? "size-(--size-control)" : "size-(--size-control-lg)", lit && "text-foreground ring-1 ring-primary", letters !== undefined && "font-mono text-caption font-semibold")} data-device-tile-lit={lit ? "true" : undefined} data-device-tile-letters={letters}>
    {Icon ? <Icon className={compact ? "size-(--size-icon)" : "size-(--size-icon-lg)"} /> : letters}
  </span>;
}
