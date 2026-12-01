import { translate } from "./i18n/client";
import type { Relation } from "./lineage";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";

// How a relationship focus ends (PRD S6 B15). The control the operator
// pressed shows it in flight until the core's receipt,
// `status.pane_focus_request`, names its request: a focus that landed needs no
// mark, and a failed one is said once in the window's corner, with Retry when
// the core says it can be retried, as a page that did not open is. The answer
// is taken the moment it arrives, because the receipt is one slot that the
// next focus asked from any page replaces.

/** The one corner notice a failed relationship focus raises; a newer one replaces it. */
export const RELATION_NOTICE = "relation_focus";

/** Ends the focus in flight with a failure: the corner says why, and offers Retry when it can be retried. */
export function failRelation(relation: Relation, message: string, retryable: boolean): void {
  const ui = useUiStore.getState();
  ui.setRelation(null);
  ui.showNotice({
    // It tells what already happened and leaves on its own, Retry or not:
    // the control that asked can ask again (operator decision 2026-12-01).
    level: "info",
    key: RELATION_NOTICE,
    text: message,
    refreshable: false,
    ...(retryable ? { retryFocus: { requestId: relation.requestId, sourcePaneId: relation.sourcePaneId, targetPaneId: relation.targetPaneId, label: relation.label } } : {}),
  });
}

useShellStore.subscribe((state, previous) => {
  const outcome = state.rest?.status?.pane_focus_request;
  if (outcome === previous.rest?.status?.pane_focus_request) return;
  const { relation, setRelation, dismissNotices } = useUiStore.getState();
  // A focus said as not answered in time that the core then lands needs no notice.
  if (outcome?.phase === "succeeded") dismissNotices((notice) => notice.retryFocus?.requestId === outcome.request_id);
  if (!relation || outcome?.request_id !== relation.requestId || outcome.phase === "pending") return;
  if (outcome.phase === "failed") failRelation(relation, outcome.message ?? translate("agents.relation.openFailed", { name: relation.label }), outcome.retryable);
  else setRelation(null);
});
