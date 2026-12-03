// A pane's relatives in the delegation tree (PRD S6 D-07, B14-B16), read from
// what the core already projects on each pane: `lineage_path` for its
// ancestors and their children. Moving to one is a
// focus_pane that carries a request id; the core owns the outcome, so a
// click's pending state lasts until its answer, never a guess, and a failed
// answer is said in the window's corner (`relationAnswer.ts`).

import type { TFunction } from "i18next";
import { statusText } from "./agentStatus";
import type { AgentChip, LineageStep, PaneRow, StatusTone } from "./snapshot";

/**
 * The one focus the shell asked for by relationship, and where it was asked
 * from, while it is in flight: the core's answer, or no answer in time,
 * ends it (`relationAnswer.ts`).
 */
export type Relation = { requestId: string; sourcePaneId: string; targetPaneId: string; label: string };

/** How long a relationship focus waits for the core's answer before it reads as failed. */
export const RELATION_ANSWER_TIMEOUT_MS = 15_000;

/** Whether the focus in flight is the one asked from `sourcePaneId` for `targetPaneId`. */
export function relationPending(relation: Relation | null, sourcePaneId: string, targetPaneId: string | null | undefined): boolean {
  return relation !== null && relation.sourcePaneId === sourcePaneId && relation.targetPaneId === targetPaneId;
}

/** The step a Return goes back to: the parent, the step before this pane. */
function parentStep(pane: PaneRow): LineageStep | null {
  const path = pane.lineage_path ?? [];
  return path.length >= 2 ? (path[path.length - 2] ?? null) : null;
}

/** A chip's full name for its tooltip and accessible name: who, what state, and what it said. */
export function chipTitle(t: TFunction<"translation">, chip: AgentChip): string {
  return [chip.label, statusText(t, chip.status_code), chip.detail].filter(Boolean).join(" · ");
}

/** Maps the core's semantic tone to this surface's existing tokens. */
export function toneClass(tone: StatusTone): string {
  return TONE_CLASSES[tone.kind] + (tone.read ? " opacity-(--opacity-read-status)" : "");
}

const TONE_CLASSES = { error: "text-destructive", warning: "text-warning", working: "text-status-working", success: "text-success", subtle: "text-subtle-foreground", news: "text-foreground" };

/**
 * A status mark's colour: the tone's, except that a quiet mark (Seen, idle,
 * stopped) keeps one grey in every color theme (hide-color-theme B11), while
 * quiet text keeps following the palette.
 */
export function markToneClass(tone: StatusTone): string {
  return (tone.kind === "subtle" ? "text-status-seen" : TONE_CLASSES[tone.kind]) + (tone.read ? " opacity-(--opacity-read-status)" : "");
}

export function chipTone(chip: Pick<AgentChip, "tone">): string {
  return toneClass(chip.tone);
}

export type RelationEntry = { paneId: string; label: string; relation: "parent" | "sibling"; chip: AgentChip | null };

/**
 * The relationship menu's rows (B16): the parent, then the other children of
 * that parent. Each is opened only by its row's explicit Open; this pane's own
 * children are reached from its tree button, not the menu.
 */
export function relationEntries(pane: PaneRow): RelationEntry[] {
  const entries: RelationEntry[] = [];
  const parent = parentStep(pane);
  if (parent) entries.push({ paneId: parent.pane_id, label: parent.label, relation: "parent", chip: null });
  const self = pane.lineage_path?.[pane.lineage_path.length - 1];
  for (const sibling of self?.siblings ?? []) {
    if (sibling.pane_id !== pane.id) entries.push({ paneId: sibling.pane_id, label: sibling.label, relation: "sibling", chip: sibling });
  }
  return entries;
}
