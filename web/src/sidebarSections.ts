import { SIDEBAR_SECTIONS, sidebarSectionsOf, type SidebarSection, type SidebarSections } from "./snapshot";

/** Sections that can be hidden from the sidebar and restored in Settings (`목록` is always shown). */
export type HideableSidebarSection = Exclude<SidebarSection, "list">;

export const HIDEABLE_SIDEBAR_SECTIONS: readonly HideableSidebarSection[] = ["shortcuts", "bots"];

export function canHideSidebarSection(section: SidebarSection): section is HideableSidebarSection {
  return section !== "list";
}

/**
 * Sections currently rendered in the sidebar, in display order.
 * Excludes hidden sections (except `list`, which can never be hidden) and sections
 * unavailable in the current sidebar state (for example `bots` when Hide Bot is off
 * or the focused device is disconnected).
 */
export function visibleSidebarSections(
  sections: SidebarSections,
  available: ReadonlySet<SidebarSection>,
): SidebarSection[] {
  const hidden = new Set(sections.hidden);
  return sections.order.filter((section) => available.has(section) && (!hidden.has(section) || section === "list"));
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

/** Pure core-equivalent reducer for gallery and unit-test fixtures handling `sidebar_sections_set`. */
export function applySidebarSectionsEvent(
  current: SidebarSections,
  payload: Record<string, unknown>,
): SidebarSections {
  const next: SidebarSections = {
    order: [...current.order],
    folded: [...current.folded],
    hidden: [...current.hidden],
  };
  if (Array.isArray(payload.order)) {
    const valid = payload.order.filter((item): item is SidebarSection => SIDEBAR_SECTIONS.includes(item as SidebarSection));
    if (valid.length === SIDEBAR_SECTIONS.length && new Set(valid).size === SIDEBAR_SECTIONS.length) {
      next.order = valid;
    }
  }
  const fold = payload.fold as { section?: unknown; folded?: unknown } | undefined;
  if (fold && SIDEBAR_SECTIONS.includes(fold.section as SidebarSection) && typeof fold.folded === "boolean") {
    const section = fold.section as SidebarSection;
    next.folded = fold.folded
      ? next.folded.includes(section) ? next.folded : [...next.folded, section]
      : next.folded.filter((entry) => entry !== section);
  }
  const hide = payload.hide as { section?: unknown; hidden?: unknown } | undefined;
  if (hide && SIDEBAR_SECTIONS.includes(hide.section as SidebarSection) && typeof hide.hidden === "boolean") {
    const section = hide.section as SidebarSection;
    if (!(hide.hidden && !canHideSidebarSection(section))) {
      next.hidden = hide.hidden
        ? next.hidden.includes(section) ? next.hidden : [...next.hidden, section]
        : next.hidden.filter((entry) => entry !== section);
    }
  }
  return sidebarSectionsOf(next);
}
