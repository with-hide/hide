// A short list of Project Memory cards, drawn by the product's own Memory tab over four invented cards:
// what the project's agents were told, which kind of fact each is, and how often it was used.
import { useLayoutEffect, useMemo } from "react";
import { createActions } from "../../actions";
import { MemoryTab } from "../../MemoryTab";
import type { MemoryRow, ProjectMemory, SnapshotRest } from "../../snapshot";
import { useShellStore } from "../../store";
import { useUiStore } from "../../ui";
import { minutesAgo } from "../fixtures/agent";
import { docsProject } from "../fixtures/project";
import { PartFrame } from "../frame";

const DAY = 1440;
const card = (number: number, title: string, kind: MemoryRow["kind"], given: number, pulled: number, human: number, age: number): MemoryRow => ({
  number, title, kind, provided_session_count: given, pull_count: pulled, human_source_count: human, updated_at_unix_ms: minutesAgo(age), learned_at_unix_ms: minutesAgo(age), verifying: false, promotion: null, stale: false,
});
const ROWS: MemoryRow[] = [
  { ...card(3, "Run the tests with scripts/verify.sh, not by hand", "rule", 9, 12, 5, DAY), asked_sessions: 5 },
  card(7, "The orders API keeps its old endpoint for one release", "decision", 6, 4, 2, 3 * DAY),
  card(12, "The staging database resets every night at 02:00", "fact", 4, 2, 1, 5 * DAY),
  { ...card(17, "Run one e2e test by its file path, not by a word", "habit", 0, 0, 0, 2 * DAY), habit: { sessions: 4, given: true, repeated: 0, quiet: true } },
];

function fixture() {
  const { rest, project, checkout } = docsProject();
  rest.navigator!.focused_workspace_id = project.id;
  rest.navigator!.focused_checkout_id = checkout.id;
  const memory: ProjectMemory = {
    workspace_id: project.id, unavailable: null, loading: false, enabled: true, capacity_reached: false, evicted_cards: 0, evicted_through_unix_ms: null,
    rows: ROWS, questions: [], analysis: "idle", consent_required: false, usable_cards: ROWS.length, checking_card: null, check_resume_at_unix_ms: null, forgotten: null, pending_action: null, expanded: null, search: null, preparing_hooks: false, action_failure: null, archived: [],
  };
  const ready: SnapshotRest = {
    ...rest,
    status: {
      ...rest.status!,
      background_ai: {
        enabled: true, provider: "claude", chosen: true, unavailable_reason: null,
        providers: [{ id: "claude", label: "Claude Code", agent: "claude-code", state: "ready", headline: "Ready", message: null, installed: true, selectable: true, retry_at_ms: null, model: "", models: [], models_fixed: false, cli_default: true, models_unavailable_reason: null, device_id: null, login_checked: true, weekly: null, past_limit: false }], profile: null, profile_missing: false, device: null, model: "", agent_summary: false, fallback: [], refusal: null, usage_limit: null, memory: true, memory_notice: false, model_picked: true,
      },
    },
  };
  return { rest: ready, memory };
}

export default function MemoryCardsPart() {
  const { rest, memory } = useMemo(fixture, []);
  const actions = useMemo(() => createActions(() => true), []);
  useLayoutEffect(() => {
    useShellStore.setState({ rest, agents: [], connection: "gone", memory: { project: memory } });
    useUiStore.setState({ screen: { kind: "workspace" } });
  }, [rest, memory]);
  return (
    <PartFrame part="memory-cards">
      <div className="flex min-w-0 flex-col rounded-md border border-border bg-card"><MemoryTab actions={actions} /></div>
    </PartFrame>
  );
}
