// Hide's divider for a delegated session that ended its turn without a word to its parent.
// Desk, a pane's conversation and the phone share the caption. The screen hands in the session's name.

import type { ReactNode } from "react";
import type { SessionEnd } from "../../desk";
import { formatDateTime } from "../../i18n/format";
import { requireInterfaceLanguage } from "../../i18n/locale";
import { useInterfaceTranslation } from "../../i18n/translator";
import { cn } from "../../lib/utils";
import { RuleLine } from "./rule-line";

const REASON = {
  interrupted: "conversation.end.reason.interrupted",
  error: "conversation.end.reason.error",
  limit: "conversation.end.reason.limit",
} as const;

/** How a session's turn ended: `done`, `stopped`, or `exited` for a program that ended mid-turn. */
export type EndState = "done" | "stopped" | "exited";

export function endState(end: SessionEnd): EndState {
  return !end.stopped ? "done" : end.reason === "exited" ? "exited" : "stopped";
}

/** An end in words, the same wherever it is drawn: 끝남, 멈춤 with why (중단됨, 오류, 사용 한도), or 종료됨. */
export function useEndWords(end: SessionEnd): string {
  const { t } = useInterfaceTranslation();
  const state = endState(end);
  const word = state === "done" ? t("conversation.end.done") : state === "exited" ? t("conversation.end.exited") : t("conversation.end.stopped");
  const reason = end.stopped && end.reason !== null && Object.hasOwn(REASON, end.reason) ? t(REASON[end.reason as keyof typeof REASON]) : null;
  return reason === null ? word : `${word} · ${reason}`;
}

/**
 * ✓ for a turn that finished, ■ for one that stopped; then the session (`name`, the screen's own chip, else the name
 * Hide wrote), 끝남, 멈춤 with why (중단됨, 오류, 사용 한도) or 종료됨 for a program that ended mid-turn, and the time
 * where Hide knows it. The phone draws an end so; the desktop draws it as a node on the activity rail (`RailEnd`).
 */
export function SessionEndLine({ end, name }: { end: SessionEnd; name?: ReactNode }) {
  const { i18n } = useInterfaceTranslation();
  const state = endState(end);
  const words = useEndWords(end);
  const time = end.atMs === null ? null : formatDateTime(requireInterfaceLanguage(i18n.language), end.atMs, { hour: "2-digit", minute: "2-digit", hourCycle: "h23" });
  return (
    <RuleLine align="center" data-conversation-end={state}>
      <span aria-hidden="true" className={cn("w-(--size-icon) shrink-0 text-center", end.stopped ? "text-destructive" : "text-success")}>{end.stopped ? "■" : "✓"}</span>
      <span className="min-w-0 max-w-1/2 shrink truncate" data-end-session="true">{name ?? end.session.name}</span>
      <span className="shrink-0" data-end-words="true">{time === null ? words : `${words} · ${time}`}</span>
    </RuleLine>
  );
}
