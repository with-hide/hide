import { settledRelation } from "./lineage";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";

// A relationship focus keeps the core's answer on itself (PRD S6 B15): the
// receipt, `status.pane_focus_request`, is one slot that the next focus asked
// from any page replaces, so a focus read from the slot alone turned back to
// `여는 중…` in the Agent area once a later open replaced its answer, and
// stayed there until Dismiss. This reads the slot on every snapshot, whether
// or not a pane header is drawn: a focus that landed is dropped, and a failed
// one keeps its reason and Retry until the operator acts on it.

useShellStore.subscribe((state, previous) => {
  const outcome = state.rest?.status?.pane_focus_request;
  if (outcome === previous.rest?.status?.pane_focus_request) return;
  const { relation, setRelation } = useUiStore.getState();
  if (!relation) return;
  const settled = settledRelation(relation, outcome);
  if (settled !== relation) setRelation(settled);
});
