// What a pane's second row and its head say of an ask (docs/ui-behavior/agent-panes.md): which band is the operator's
// to answer, the word it leads with, whose it is, and which of the session's kept questions it already says.

import type { TFunction } from "i18next";
import { useEffect, useMemo, useState } from "react";
import { statusText } from "./agentStatus";
import { askWhat } from "./components/agent-tree";
import type { HumanTurnTarget } from "./components/human-turn";
import { useUiStore } from "./ui";
import { questionName, waitingAnswers, type WaitingAnswers } from "./paneAnswers";
import { allAgents } from "./paneAgents";
import type { AgentRow, AskSubject, PaneBand, PaneHeader } from "./snapshot";
import { useShellStore } from "./store";

type T = TFunction<"translation">;

/** A question the pane's agent put to the operator that still waits. */
export type OpenAsk = NonNullable<AgentRow["open_asks"]>["items"][number];

export type PaneQuestions = { asks: OpenAsk[]; waiting: WaitingAnswers[]; /** The session that asks, none while it asks nothing. */ session: string | null };

/**
 * The questions the pane's agent put to the operator that still wait, oldest first (status-model.md, A question still
 * waiting), and the answers to others of them that wait for the agent's rest: a question answered so is asked no more.
 */
export function usePaneQuestions(paneId: string): PaneQuestions {
  const open = useShellStore((state) => allAgents(state.agents, state.rest?.status?.remote).find((agent) => agent.pane_id === paneId)?.open_asks ?? null);
  return useMemo(() => {
    const waiting = waitingAnswers(open);
    const answered = answeredIn(waiting);
    return { asks: (open?.items ?? []).filter((ask) => !answered.has(questionName(ask.text))), waiting, session: open?.session.session_id ?? null };
  }, [open]);
}

/** `취소` on waiting answers opens their sheet once the core gave them back: `onBack` runs when it granted the request handed to what this returns, and for no other pane's. */
export function useTakenBack(onBack: () => void): (request: string) => void {
  const [pressed, setPressed] = useState<string | null>(null);
  const back = useUiStore((state) => pressed !== null && state.answersTakenBack.granted.includes(pressed));
  useEffect(() => {
    if (!back) return;
    setPressed(null);
    onBack();
  }, [back]);
  return setPressed;
}

const answeredIn = (waiting: readonly WaitingAnswers[]) => new Set(waiting.flatMap(({ answers }) => answers.map(({ question }) => question)));

/** Whether what a band asks is answered already, the answer waiting for the agent's rest. */
export function answerWaits(band: PaneBand | null, waiting: readonly WaitingAnswers[]): boolean {
  const subject = ownQuestion(band) ? band.subject : null;
  return subject?.cause === "open_ask" && answeredIn(waiting).has(questionName(subject.line));
}

/** The pane's own work left: not the operator's to answer, so it is drawn as a turn and not as an ask. */
export function unfinished(band: PaneBand): boolean {
  return band.kind === "stopped" && !band.raised;
}

/** Whether what the header holds waits on the operator: the pane's own approval, question or block, or a raised descendant's ask. */
export function asksOperator(header: PaneHeader | undefined): boolean {
  return header?.band != null && !unfinished(header.band);
}

/** The pane's own question, the one ask that is also one of its waiting questions; a raised descendant's, an approval and a stop are not. */
export function ownQuestion(band: PaneBand | null): band is PaneBand {
  return band !== null && band.kind === "answer" && !band.raised;
}

/**
 * The kept question the pane's own ask is, none for one the agent asks on its own screen (`onScreen`) or the core asks
 * for it. A turn that only asks its open questions again is said in one line of its own over them, and is those
 * questions, not one more.
 */
export function laidAsk(asks: readonly OpenAsk[], band: PaneBand | null, onScreen: boolean): OpenAsk | null {
  if (!ownQuestion(band)) return null;
  const laid = band.subject?.cause === "open_ask" ? band.subject.id : null;
  return asks.find((ask) => ask.id === laid) ?? asks.find((ask) => ask.text === band.reason) ?? (band.subject || onScreen ? null : asks[0] ?? null);
}

/** A used-up usage limit asks nothing: whoever it stopped is blocked. */
const atLimit = (subject: AskSubject | null | undefined) => subject?.cause === "screen" && subject.asks === "usage_limit";

/** An ask's word, before what is asked: a block by its own, any other by its verb; work left is `일 남음`, as its row's line says. */
export function bandWord(t: T, band: PaneBand): string {
  if (band.raised) return atLimit(band.raised.subject) ? t("agentSessions.tag.blocked") : t(`agentSessions.verb.${band.raised.verb}`);
  if (band.kind === "approval" || band.kind === "answer") return t(`agentSessions.verb.${band.kind}`);
  return band.kind === "blocked" ? t("agentSessions.tag.blocked") : statusText(t, "unfinished");
}

/** What a band asks, or what stopped the pane. */
export function bandText(t: T, band: PaneBand): string {
  if (band.raised) return askWhat(t, band.raised.verb, band.raised.what, band.raised.subject);
  if (band.kind === "approval" || band.kind === "answer") return askWhat(t, band.kind, band.reason, band.subject);
  return band.subject ? askWhat(t, "answer", null, band.subject) : band.reason ?? "";
}

/** The band's person's turn, whose Done settles it: a raised child's from its lead, the pane's own from its row. */
export function bandHumanTurn(band: PaneBand, self: AgentRow | undefined): HumanTurnTarget | null {
  const raised = band.raised ?? null;
  const human = raised ? (raised.subject?.cause === "human_turn" ? raised.subject : null) : band.subject?.cause === "human_turn" ? band.subject : null;
  return human ? { id: human.id, kind: human.kind, place: human.place, device_id: raised ? raised.open_device_id : self?.human_turn?.device_id } : null;
}
