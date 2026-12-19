import type { TFunction } from "i18next";
import { SIDEBAR_SECTIONS, type SidebarSection, type SidebarSections } from "./snapshot";

/** Sections that can be hidden from the sidebar and restored in Settings (`목록` is always shown). */
export type HideableSidebarSection = Exclude<SidebarSection, "list">;

export function canHideSidebarSection(section: SidebarSection): section is HideableSidebarSection {
  return section !== "list";
}

export const HIDEABLE_SIDEBAR_SECTIONS: readonly HideableSidebarSection[] = SIDEBAR_SECTIONS.filter(canHideSidebarSection);

/** One localized display name per sidebar section, reusing `deskBots.section` for `bots`. */
export function sidebarSectionLabel(section: SidebarSection, t: TFunction<"translation">): string {
  return section === "bots" ? t("deskBots.section") : t(`sidebar.section.${section}`);
}

/**
 * Sections currently rendered in the sidebar, in display order.
 * Excludes hidden sections (validated by the core) and sections unavailable in
 * the current sidebar state (for example `bots` when Hide Bot is off or the
 * focused device is disconnected).
 */
export function visibleSidebarSections(
  sections: SidebarSections,
  available: ReadonlySet<SidebarSection>,
): SidebarSection[] {
  const hidden = new Set(sections.hidden);
  return sections.order.filter((section) => available.has(section) && !hidden.has(section));
}

/** The visible neighbor directly above or below `section`, or null when `section` is already at that edge. */
export function adjacentSidebarSection(
  visible: readonly SidebarSection[],
  section: SidebarSection,
  direction: "up" | "down",
): SidebarSection | null {
  const index = visible.indexOf(section);
  if (index === -1) return null;
  const neighborIndex = direction === "up" ? index - 1 : index + 1;
  return visible[neighborIndex] ?? null;
}

/**
 * Moves `section` past its nearest visible neighbor in `direction`, keeping
 * hidden or temporarily unavailable sections in their relative slots so a single
 * press always produces a visible move. Returns null when `section` cannot move.
 */
export function moveSidebarSection(
  order: readonly SidebarSection[],
  visible: readonly SidebarSection[],
  section: SidebarSection,
  direction: "up" | "down",
): SidebarSection[] | null {
  const target = adjacentSidebarSection(visible, section, direction);
  if (target === null) return null;
  const next = order.filter((entry) => entry !== section);
  const targetIndex = next.indexOf(target);
  if (targetIndex === -1) return null;
  const insertAt = direction === "up" ? targetIndex : targetIndex + 1;
  next.splice(insertAt, 0, section);
  return next;
}
