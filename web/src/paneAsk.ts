// What a pane's second row and its head say of an ask (docs/ui-behavior/agent-panes.md): which band is the operator's
// to answer, the word it leads with, whose it is, and which of the session's kept questions it already says.

import type { TFunction } from "i18next";
import { statusText } from "./agentStatus";
import { askWhat } from "./components/agent-tree";
import type { HumanTurnTarget } from "./components/human-turn";
import { allAgents } from "./paneAgents";
import type { AgentRow, PaneBand, PaneHeader } from "./snapshot";
import { useShellStore } from "./store";

type T = TFunction<"translation">;

/** A question the pane's agent put to the operator that still waits. */
export type OpenAsk = NonNullable<AgentRow["open_asks"]>["items"][number];

const NO_ASKS: OpenAsk[] = [];

/** The questions the pane's agent put to the operator that still wait, oldest first (status-model.md, A question still waiting). */
export function useOpenAsks(paneId: string): OpenAsk[] {
  return useShellStore((state) => allAgents(state.agents, state.rest?.status?.remote).find((agent) => agent.pane_id === paneId)?.open_asks?.items ?? NO_ASKS);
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

/** The kept question the pane's own ask is, none for one the agent asks on its own screen or the core asks for it. */
export function laidAsk(asks: readonly OpenAsk[], band: PaneBand | null): OpenAsk | null {
  if (!ownQuestion(band)) return null;
  const laid = band.subject?.cause === "open_ask" ? band.subject.id : null;
  return asks.find((ask) => ask.id === laid) ?? asks.find((ask) => ask.text === band.reason) ?? null;
}

/** An ask's word, before what is asked: a block by its own, any other by its verb; work left is `일 남음`, as its row's line says. */
export function bandWord(t: T, band: PaneBand): string {
  if (band.raised) return t(`agentSessions.verb.${band.raised.verb}`);
  if (band.kind === "approval" || band.kind === "answer") return t(`agentSessions.verb.${band.kind}`);
  return band.kind === "blocked" ? t("agentSessions.tag.blocked") : statusText(t, "unfinished");
}

/** What a band asks, or what stopped the pane. */
export function bandText(t: T, band: PaneBand): string {
  if (band.raised) return askWhat(t, band.raised.verb, band.raised.what, band.raised.subject);
  if (band.kind === "approval" || band.kind === "answer") return askWhat(t, band.kind, band.reason, band.subject);
  return band.reason ?? "";
}

/** The band's person's turn, whose Done settles it: a raised child's from its lead, the pane's own from its row. */
export function bandHumanTurn(band: PaneBand, self: AgentRow | undefined): HumanTurnTarget | null {
  const raised = band.raised ?? null;
  const human = raised ? (raised.subject?.cause === "human_turn" ? raised.subject : null) : band.subject?.cause === "human_turn" ? band.subject : null;
  return human ? { id: human.id, kind: human.kind, place: human.place, device_id: raised ? raised.open_device_id : self?.human_turn?.device_id } : null;
}
