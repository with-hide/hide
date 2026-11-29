import type { WorkingPhase } from "../../desk";
import type { MessageKey } from "../../i18n/catalogs";
import { useInterfaceTranslation } from "../../i18n/translator";
import { Elapsed } from "../elapsed";
import { WorkingOwl } from "../../WorkingOwl";

const PHASE_WORDS = {
  thinking: "desk.working.thinking",
  answering: "desk.working.answering",
  sessions: "desk.working.sessions",
  files: "desk.working.files",
  editing: "desk.working.editing",
  letters: "desk.working.letters",
  starts: "desk.working.starts",
  other: "desk.working.other",
} as const satisfies Record<WorkingPhase, MessageKey>;

/**
 * When the working line's time counts from, on every screen that draws it (beside Desk, a pane's conversation mode, the
 * phone): the call running now when its record names its start, else the turn's start, the row's
 * `last_prompt_at_unix_ms`, which the core moves in the same state change that turns the row working. A running call
 * that began before the turn did is the last turn's call left open, which the session read has not replaced yet.
 */
export function workingLineSince(turnStart: number | null, callStart: number | null): number | null {
  if (callStart === null) return turnStart;
  return turnStart === null ? callStart : Math.max(turnStart, callStart);
}

/**
 * The one line that says an agent is working (feedback 1 c3), at the foot of
 * Desk's conversation and of a session's thread alike: Hide's small owl
 * looking about (`WorkingOwl`), what it does now in a
 * short word from a closed set, then how long the turn has run. Only the word
 * moves, a slow shimmer (`.working-shimmer`), still under reduced motion; the
 * time stays still. Its height is fixed, so the conversation does not jump
 * when it goes. The caller draws it from the moment a turn starts until it
 * ends, and not while the turn waits on the operator.
 */
export function WorkingLine({ phase, since }: { phase: WorkingPhase; since: number | null }) {
  const { t } = useInterfaceTranslation();
  return (
    <p role="status" className="flex h-(--size-control-compact) shrink-0 items-center gap-xxs text-caption text-muted-foreground" data-working-line={phase}>
      <WorkingOwl className="mr-xxs" />
      <span className="working-shimmer">{t(PHASE_WORDS[phase])}</span>
      {since !== null ? <><span aria-hidden="true">·</span><Elapsed since={since} /></> : null}
    </p>
  );
}
