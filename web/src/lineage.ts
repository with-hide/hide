// A pane's relatives in the delegation tree (PRD S6 D-07, B14-B16), read from
// what the core already projects on each pane: `lineage_path` for its
// ancestors and their children. Moving to one is a
// focus_pane that carries a request id; the core owns the outcome, so a
// click's pending, failed and retry states are its answer, never a guess.

import type { TFunction } from "i18next";
import { statusText } from "./agentStatus";
import type { AgentChip, LineageStep, PaneFocusRequest, PaneRow, StatusTone } from "./snapshot";

/**
 * The one focus the shell asked for by relationship, and where it was asked
 * from. `timedOut` is set when no answer arrived in time: a send the socket
 * dropped, or a refusal that wrote no receipt, must not leave it pending.
 * `failure` is the core's failed answer, kept here once the receipt names
 * this request (`settledRelation`).
 */
export type Relation = { requestId: string; sourcePaneId: string; targetPaneId: string; label: string; timedOut?: boolean; failure?: { message: string | null; retryable: boolean } };

/** How long a relationship focus waits for the core's answer before it reads as failed. */
export const RELATION_ANSWER_TIMEOUT_MS = 15_000;

export type RelationState = { phase: "pending" } | { phase: "failed"; message: string; retryable: boolean } | null;

/**
 * The relation with the core's answer taken onto it: a focus that landed
 * needs no mark and is gone, a failed one keeps the core's reason and whether
 * it can be retried, and one the receipt does not answer yet comes back as it
 * is. The answer has to live on the relation because the receipt is one slot
 * that the next focus, asked from any page, replaces; read from the slot
 * alone, an answered focus would read as in flight again.
 */
export function settledRelation(relation: Relation, outcome: PaneFocusRequest | null | undefined): Relation | null {
  if (relation.failure || outcome?.request_id !== relation.requestId || outcome.phase === "pending") return relation;
  if (outcome.phase === "failed") return { ...relation, failure: { message: outcome.message, retryable: outcome.retryable } };
  return null;
}

/**
 * Where the request stands: the answer the relation keeps, else the core's
 * receipt. Until either names this request it is still in flight; a
 * succeeded one needs no mark.
 */
export function relationState(relation: Relation | null, outcome: PaneFocusRequest | null | undefined, t: TFunction<"translation">): RelationState {
  const settled = relation && settledRelation(relation, outcome);
  if (!settled) return null;
  if (settled.failure) {
    return { phase: "failed", message: settled.failure.message ?? t("agents.relation.openFailed", { name: settled.label }), retryable: settled.failure.retryable };
  }
  if (settled.timedOut) return { phase: "failed", message: t("agents.relation.timeout", { name: settled.label }), retryable: true };
  return { phase: "pending" };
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

const TONE_CLASSES = { error: "text-destructive", warning: "text-warning", working: "text-agent-working", success: "text-success", subtle: "text-subtle-foreground", news: "text-foreground" };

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
