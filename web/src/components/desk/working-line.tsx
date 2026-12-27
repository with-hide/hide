import type { ReactNode } from "react";
import type { WorkingPhase } from "../../desk";
import type { MessageKey } from "../../i18n/catalogs";
import { useInterfaceTranslation } from "../../i18n/translator";
import { Elapsed } from "../elapsed";
import { cn } from "../../lib/utils";
import type { LineWords } from "../../talkLines";
import { WaitRing } from "./desk-composer";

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

/** The turn a thread's line runs but does not say, since its work's words or lines (`wordless`) stand in its place: what the line's name still tells. */
export function unsaidTurn(t: ReturnType<typeof useInterfaceTranslation>["t"], words: Pick<LineWords, "text" | "turn">, wordless = false): string | null {
  return words.turn && (wordless || words.text !== null) ? workingWords(t, words.turn.phase, words.turn.place, words.turn.line) : null;
}

/**
 * The one line that says an agent is working (frame fXcC-a1HGH ①, operator 2026-12-18, in place of the owl's line of
 * feedback 1 c3), at the foot of Desk's conversation, of a bot's thread, of a session's thread and of the small ask
 * window alike: a small turning ring, what it does now in a short word from a closed set, or on a Hide Bot thread Hide
 * AI's line for the turn once it came (`line`), and how long the turn has run at the line's right end. Only the word
 * moves, a slow shimmer (`.working-shimmer`), still under reduced motion, as the ring is; the time stays still. Its
 * height is fixed, so the conversation does not jump when it goes. The caller draws it from the moment a message is
 * sent until its turn ends, and not while the turn waits on the operator; a Hide Bot thread's says `불러오는 중` while
 * its seat's process opens and `대기 n번째` (`place`) while it waits for a seat (mission-132). `beside` stands right
 * after the word, as a room's reply bar puts its thread's PR mark there (`생각 중 · ⑂#12`, operator 2026-12-10) and a
 * conversation the command that runs now (`LiveCall`), so a command that comes and goes moves nothing around the line.
 * `dense`, a line of two under a thread's title in a list, is as tall as its words with the time after a `·` beside
 * them and no ring, since the row's own mark already turns. A step's word never gives way; Hide AI's line (`line`)
 * does, cut with `…` so the mark beside it and the time stay whole in a reply bar too narrow for it.
 */
export function WorkingLine({ phase, since, place, line, dense = false, beside = null, className }: { phase: WorkingPhase; since: number | null; place?: number; /** Hide AI's line for the turn, said in place of the word (a Hide Bot thread's, PRD bot-thread-analysis B6). */ line?: string; /** As tall as its words, for a line of two under a thread's title. */ dense?: boolean; beside?: ReactNode; /** Its size, where the words beside it are not a caption's. */ className?: string }) {
  const { t } = useInterfaceTranslation();
  return (
    <p role="status" className={cn("flex min-w-0 items-center gap-xs whitespace-nowrap text-caption text-muted-foreground", dense ? "h-lh gap-xxs" : "h-(--size-control-compact)", !line && "shrink-0", className)} data-working-line={phase} data-working-line-ai={line ? "true" : undefined}>
      {dense ? null : <WaitRing className="size-(--size-icon-sm) border-t-muted-foreground" />}
      <span className={cn("working-shimmer min-w-0 truncate", !line && "shrink-0")}>{workingWords(t, phase, place, line)}</span>
      {beside}
      {since === null ? null : dense ? <><span aria-hidden="true">·</span><Elapsed since={since} /></> : <span className="ml-auto shrink-0 pl-sm tabular-nums" data-working-line-time="true"><Elapsed since={since} /></span>}
    </p>
  );
}
