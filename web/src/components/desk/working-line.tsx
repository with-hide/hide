import type { ReactNode } from "react";
import type { WorkingPhase } from "../../desk";
import type { MessageKey } from "../../i18n/catalogs";
import { useInterfaceTranslation } from "../../i18n/translator";
import { Elapsed } from "../elapsed";
import { cn } from "../../lib/utils";
import { WorkingOwl } from "../../WorkingOwl";

const PHASE_WORDS = {
  loading: "desk.working.loading",
  waiting: "desk.working.waiting",
  thinking: "desk.working.thinking",
  answering: "desk.working.answering",
  sessions: "desk.working.sessions",
  files: "desk.working.files",
  editing: "desk.working.editing",
  letters: "desk.working.letters",
  starts: "desk.working.starts",
  other: "desk.working.other",
} as const satisfies Record<WorkingPhase, MessageKey>;

/** What a working line says in words: Hide AI's line for the turn once it came, else the step's word. */
export function workingWords(t: ReturnType<typeof useInterfaceTranslation>["t"], phase: WorkingPhase, place?: number, line?: string): string {
  return line ?? (phase === "waiting" ? t(PHASE_WORDS.waiting, { place: place ?? 1 }) : t(PHASE_WORDS[phase]));
}

/**
 * The one line that says an agent is working (feedback 1 c3), at the foot of
 * Desk's conversation and of a session's thread alike: Hide's small owl
 * looking about (`WorkingOwl`), what it does now in a
 * short word from a closed set, or on a Hide Bot thread Hide AI's line for the turn once it came (`line`), then how
 * long the turn has run. Only the word
 * moves, a slow shimmer (`.working-shimmer`), still under reduced motion; the
 * time stays still. Its height is fixed, so the conversation does not jump
 * when it goes. The caller draws it from the moment a message is sent until
 * its turn ends, and not while the turn waits on the operator; a Hide Bot
 * thread's says `불러오는 중` while its seat's process opens and `대기 n번째`
 * (`place`) while it waits for a seat (mission-132). A Hide Bot surface (the
 * room's reply bar, a bot thread's foot) passes `owl={false}`: the bot's face
 * beside it already says who works, and the owl, Hide watching an agent, stays
 * in a pane's conversation (operator 2026-12-06, mission-132 thread-chips). `beside` stands between the word and the
 * time, as a room's reply bar puts its thread's PR mark there (`생각 중 · ⑂#12 · 4초`, operator 2026-12-10).
 * A step's word never gives way; Hide AI's line (`line`) does, cut with `…` so the mark beside it and the time stay
 * whole in a reply bar too narrow for it.
 */
export function WorkingLine({ phase, since, place, line, owl = true, dense = false, beside = null, className }: { phase: WorkingPhase; since: number | null; place?: number; /** Hide AI's line for the turn, said in place of the word (a Hide Bot thread's, PRD bot-thread-analysis B6). */ line?: string; owl?: boolean; /** As tall as its words, for a line of two under a thread's title. */ dense?: boolean; beside?: ReactNode; /** Its size, where the words beside it are not a caption's. */ className?: string }) {
  const { t } = useInterfaceTranslation();
  return (
    <p role="status" className={cn("flex min-w-0 items-center gap-xxs whitespace-nowrap text-caption text-muted-foreground", dense ? "h-lh" : "h-(--size-control-compact)", !line && "shrink-0", className)} data-working-line={phase} data-working-line-ai={line ? "true" : undefined}>
      {owl ? <WorkingOwl className="mr-xxs" /> : null}
      <span className="working-shimmer min-w-0 truncate">{workingWords(t, phase, place, line)}</span>
      {beside}
      {since !== null ? <><span aria-hidden="true">·</span><Elapsed since={since} /></> : null}
    </p>
  );
}
