import { ChevronDownIcon, ChevronRightIcon, EllipsisIcon } from "lucide-react";
import { useState, type ReactNode } from "react";
import { useInterfaceTranslation } from "../i18n/client";
import { cn } from "../lib/utils";
import { sidebarSectionLabel } from "../sidebarSections";
import type { SidebarSection } from "../snapshot";
import { Button } from "./ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from "./ui/dropdown-menu";
import { useReturnFocus } from "./ui/layer";
import { Hint } from "./ui/tooltip";

/**
 * Revealed on hover over the section head, while keyboard focus is inside the
 * head, while its menu is open, or on hoverless/touch inputs. Kept at opacity 0
 * (never display:none) so keyboard Tab always reaches the button.
 */
const SECTION_MORE_REVEALED =
  "opacity-0 group-hover/section-head:opacity-100 group-focus-within/section-head:opacity-100 focus-visible:opacity-100 hoverless:opacity-100";

export type SidebarSectionMenuProps = {
  section: SidebarSection;
  folded: boolean;
  /** Nearest visible section above this one, or null when already at the top. */
  above: SidebarSection | null;
  /** Nearest visible section below this one, or null when already at the bottom. */
  below: SidebarSection | null;
  onMove: (direction: "up" | "down") => void;
  onFold: (folded: boolean) => void;
  /** Provided when the section can be hidden; undefined disables `숨기기` as `항상 표시`. */
  onHide?: () => void;
};

/**
 * The `⋯` menu on a sidebar section head (mission-170): move up/down relative
 * to visible neighbors, fold to head only / expand, and hide (disabled on the
 * list block, which cannot be hidden). Uses `DropdownMenu` + `Button size="icon-xs"`
 * inside `Hint` so arrow keys, Escape, focus return and screen readers work.
 */
export function SidebarSectionMenu({ section, folded, above, below, onMove, onFold, onHide }: SidebarSectionMenuProps) {
  const { t } = useInterfaceTranslation();
  const [open, setOpen] = useState(false);
  const returnFocus = useReturnFocus(open);
  const name = sidebarSectionLabel(section, t);
  const menuLabel = t("sidebar.section.menu", { name });
  const hideable = onHide !== undefined;
  return (
    <DropdownMenu open={open} onOpenChange={setOpen}>
      <Hint label={menuLabel}>
        <DropdownMenuTrigger asChild>
          <Button
            variant="ghost"
            size="icon-xs"
            aria-label={menuLabel}
            data-sidebar-section-menu-trigger={section}
            className={cn(
              "text-muted-foreground transition-opacity",
              open ? "bg-accent text-foreground opacity-100" : SECTION_MORE_REVEALED,
            )}
          >
            <EllipsisIcon aria-hidden="true" />
          </Button>
        </DropdownMenuTrigger>
      </Hint>
      <DropdownMenuContent
        align="end"
        aria-label={menuLabel}
        onCloseAutoFocus={returnFocus}
        data-sidebar-section-menu={section}
      >
        <DropdownMenuItem
          disabled={above === null}
          data-sidebar-section-action="move-up"
          trailing={above ? t("sidebar.section.above", { name: sidebarSectionLabel(above, t) }) : t("sidebar.section.atTop")}
          onSelect={() => onMove("up")}
        >
          <span>{t("sidebar.section.moveUp")}</span>
        </DropdownMenuItem>
        <DropdownMenuItem
          disabled={below === null}
          data-sidebar-section-action="move-down"
          trailing={below ? t("sidebar.section.below", { name: sidebarSectionLabel(below, t) }) : t("sidebar.section.atBottom")}
          onSelect={() => onMove("down")}
        >
          <span>{t("sidebar.section.moveDown")}</span>
        </DropdownMenuItem>
        <DropdownMenuItem
          data-sidebar-section-action="fold"
          trailing={folded ? undefined : t("sidebar.section.foldNote")}
          onSelect={() => onFold(!folded)}
        >
          <span>{folded ? t("sidebar.section.expand") : t("sidebar.section.fold")}</span>
        </DropdownMenuItem>
        <DropdownMenuSeparator />
        <DropdownMenuItem
          disabled={!hideable}
          data-sidebar-section-action="hide"
          trailing={hideable ? t("sidebar.section.hideNote") : t("sidebar.section.alwaysShown")}
          onSelect={() => onHide?.()}
        >
          <span>{t("sidebar.section.hide")}</span>
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

/**
 * Shared head row for every movable sidebar section (`바로가기`, `봇`, `목록`):
 * clicking the title folds/unfolds to head only, and hovering or focusing the
 * head reveals its `⋯` menu. `lead` and `end` let `봇` keep its Beta chip and
 * `+` button inside the same head geometry.
 */
export function SidebarSectionHead({
  section,
  folded,
  menu,
  lead,
  end,
  className,
}: {
  section: SidebarSection;
  folded: boolean;
  menu?: SidebarSectionMenuProps;
  lead?: ReactNode;
  end?: ReactNode;
  className?: string;
}) {
  const { t } = useInterfaceTranslation();
  const label = sidebarSectionLabel(section, t);
  const foldHint = folded ? t("sidebar.section.expand") : t("sidebar.section.fold");
  return (
    <div
      data-sidebar-section-head={section}
      className={cn("group/section-head flex h-(--size-sidebar-section-header) shrink-0 items-center justify-between gap-xs px-sm", className)}
    >
      {lead ?? (
        <Hint label={foldHint}>
          <Button
            variant="ghost"
            size="sm"
            aria-expanded={!folded}
            data-sidebar-section-fold={section}
            onClick={() => menu?.onFold(!folded)}
            className="h-(--size-control-sm) gap-xxs px-xs text-micro font-medium text-muted-foreground"
          >
            <span>{label}</span>
            {folded ? <ChevronRightIcon aria-hidden="true" className="size-(--size-icon-sm)" /> : <ChevronDownIcon aria-hidden="true" className="size-(--size-icon-sm)" />}
          </Button>
        </Hint>
      )}
      <div className="flex shrink-0 items-center gap-xxs">
        {end}
        {menu ? <SidebarSectionMenu {...menu} /> : null}
      </div>
    </div>
  );
}
