import { CircleHelpIcon } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { useInterfaceTranslation } from "../i18n/client";
import { cn } from "../lib/utils";
import { Button } from "./ui/button";

/**
 * A question the agent put to the operator that still waits: the record's id, its words and when it was asked.
 * `quoted_at_unix_ms` is when a later answer asked it again in the sentence `quote` holds now.
 * `untilAnswered` marks one 무시하기 cannot put away, which only its answer ends (a Hide Bot thread's card that waits,
 * a session's call or a mission's question): its row has no `×`.
 * `answeredThere` marks one answered where it stands and never from the box under it (a card's choices, a session's
 * question the thread lists, Hide's own question for using the screen): its row has no `답하기`.
 */
export type AskLine = { id: string; first_id?: string; text: string; at_unix_ms: number; quote?: string; quoted_at_unix_ms?: number; operator_only?: boolean; untilAnswered?: boolean; answeredThere?: boolean };

/**
 * The open questions with the ones put away here (무시하기) kept in their
 * place, oldest first, while the list stays drawn: a line put away holds
 * 되돌리기 and leaves that state when the core lists it as open again after
 * it was gone. The session record, the turn card and Desk's question line
 * read this one hold. One press may put several away or bring them back, and
 * is one call of `onSet`.
 */
export function useAwayAsks(asks: readonly AskLine[], onSet: (ids: readonly string[], status: "open" | "dismissed") => void): {
  lines: AskLine[];
  isAway: (id: string) => boolean;
  putAway: (...asks: AskLine[]) => void;
  bringBack: (...ids: string[]) => void;
} {
  // `gone` is set once the core no longer lists the line; listed again after that, it is open again. `later` is what
  // stood after it as it was put away, which keeps its place among the questions one turn asked at the same moment.
  const [away, setAway] = useState<readonly { ask: AskLine; gone: boolean; later: ReadonlySet<string> }[]>([]);
  useEffect(() => {
    const open = new Set(asks.map((ask) => ask.id));
    setAway((held) => {
      const next = held.filter((one) => !(one.gone && open.has(one.ask.id))).map((one) => (one.gone || open.has(one.ask.id) ? one : { ...one, gone: true }));
      return next.length === held.length && next.every((one, index) => one === held[index]) ? held : next;
    });
  }, [asks]);
  const stoodBefore = (a: AskLine, b: AskLine) => away.some((one) => one.ask.id === a.id && one.later.has(b.id));
  const lines = [...asks, ...away.map((one) => one.ask).filter((ask) => !asks.some((open) => open.id === ask.id))]
    .sort((a, b) => a.at_unix_ms - b.at_unix_ms || Number(stoodBefore(b, a)) - Number(stoodBefore(a, b)));
  return {
    lines,
    isAway: (id) => away.some((one) => one.ask.id === id),
    putAway: (...put) => {
      onSet(put.map((ask) => ask.id), "dismissed");
      setAway((held) => [...held, ...put.map((ask) => ({ ask, gone: false, later: new Set(lines.slice(lines.findIndex((line) => line.id === ask.id) + 1).map((line) => line.id)) }))]);
    },
    bringBack: (...ids) => {
      onSet(ids, "open");
      setAway((held) => held.filter((one) => !ids.includes(one.ask.id)));
    },
  };
}

/**
 * 나를 기다리는 것 (session-record-goal-flow D-12; status-model.md, A question
 * still waiting): the agent's open questions, oldest first, each with 무시하기.
 * A line put away keeps its place with 되돌리기 while the list stays drawn, and
 * leaves that state when the core lists it as open again after it was gone.
 * The session record and the turn card draw this one list, each in its own
 * frame, which is drawn while a line is, an open one or one put away; the
 * record marks an open line in the warning colour, and the turn card, which
 * keeps the list quiet beside the pane, in its own (`mark`).
 */
export function OpenAskList({ asks, onSet, time, frame, mark = "text-warning" }: {
  asks: readonly AskLine[];
  onSet: (id: string, status: "open" | "dismissed") => void;
  /** Draws when each was asked at the line's end (the turn card). */
  time?: (at: number) => ReactNode;
  /** The list in its place, with how many still wait. */
  frame: (list: ReactNode, open: number) => ReactNode;
  /** The colour of an open line's question mark. */
  mark?: string;
}) {
  const { t } = useInterfaceTranslation();
  const { lines, isAway, putAway, bringBack } = useAwayAsks(asks, (ids, status) => ids.forEach((id) => onSet(id, status)));
  if (!lines.length) return null;
  const small = "h-auto shrink-0 px-xs py-0 text-micro";
  return frame(
    <ul className="min-w-0">
      {lines.map((ask) => {
        const dismissed = isAway(ask.id);
        return (
          <li key={ask.id} className="flex min-w-0 items-start gap-xs border-b border-border py-xs last:border-b-0" data-record-ask={ask.id} data-dismissed={dismissed ? "true" : undefined}>
            <CircleHelpIcon aria-hidden="true" className={cn("mt-xxs size-(--size-icon-sm) shrink-0", dismissed ? "text-muted-foreground" : mark)} />
            <span className={cn("min-w-0 flex-1 whitespace-normal [overflow-wrap:anywhere]", dismissed ? "text-muted-foreground line-through" : "text-foreground")} title={ask.text}>{ask.text}</span>
            {time ? time(ask.at_unix_ms) : null}
            {dismissed ? (
              <Button size="sm" variant="ghost" className={small} onClick={() => bringBack(ask.id)} data-record-ask-undo={ask.id}>{t("backlog.panel.undo")}</Button>
            ) : (
              <Button size="sm" variant="ghost" className={small} onClick={() => putAway(ask)} data-record-ask-dismiss={ask.id}>{t("sessionWork.dismiss")}</Button>
            )}
          </li>
        );
      })}
    </ul>,
    asks.length,
  );
}
