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
  error: "conversation.end.reason.error",
  limit: "conversation.end.reason.limit",
} as const;

/**
 * How a session's turn ended: `done` when it finished, `exited` when its program ended, the one red end, since only
 * then is the session gone; `cut` for a turn cut short (interrupted, an error, a usage limit) by a session that lives
 * on, a grey step of its conversation rather than an end (operator 2026-12-05).
 */
export type EndState = "done" | "cut" | "exited";

export function endState(end: SessionEnd): EndState {
  return !end.stopped ? "done" : end.reason === "exited" ? "exited" : "cut";
}

/** An end in words, the same wherever it is drawn: 끝남, 종료됨, or 차례 끊김 with why when it is not the operator's stop (오류, 사용 한도). */
export function useEndWords(end: SessionEnd): string {
  const { t } = useInterfaceTranslation();
  const state = endState(end);
  if (state === "done") return t("conversation.end.done");
  if (state === "exited") return t("conversation.end.exited");
  const word = t("conversation.end.cut");
  return end.reason !== null && Object.hasOwn(REASON, end.reason) ? `${word} · ${t(REASON[end.reason as keyof typeof REASON])}` : word;
}

const END_MARK: Record<EndState, { mark: string; tone: string }> = {
  done: { mark: "✓", tone: "text-success" },
  cut: { mark: "•", tone: "text-muted-foreground" },
  exited: { mark: "■", tone: "text-destructive" },
};

/**
 * ✓ for a turn that finished, a grey • for one cut short, a red ■ for a program that ended; then the session (`name`,
 * the screen's own chip, else the name Hide wrote), its words (`useEndWords`), and the time where Hide knows it. The
 * phone draws an end so; the desktop draws it as a node on the activity rail (`RailEnd`).
 */
export function SessionEndLine({ end, name }: { end: SessionEnd; name?: ReactNode }) {
  const { i18n } = useInterfaceTranslation();
  const state = endState(end);
  const words = useEndWords(end);
  const time = end.atMs === null ? null : formatDateTime(requireInterfaceLanguage(i18n.language), end.atMs, { hour: "2-digit", minute: "2-digit", hourCycle: "h23" });
  return (
    <RuleLine align="center" data-conversation-end={state}>
      <span aria-hidden="true" className={cn("w-(--size-icon) shrink-0 text-center", END_MARK[state].tone)}>{END_MARK[state].mark}</span>
      <span className="min-w-0 max-w-1/2 shrink truncate" data-end-session="true">{name ?? end.session.name}</span>
      <span className="shrink-0" data-end-words="true">{time === null ? words : `${words} · ${time}`}</span>
    </RuleLine>
  );
}
