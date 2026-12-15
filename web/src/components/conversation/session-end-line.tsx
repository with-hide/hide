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

export function endState(end: Pick<SessionEnd, "stopped" | "reason">): EndState {
  return !end.stopped ? "done" : end.reason === "exited" ? "exited" : "cut";
}

/**
 * An end in words, the same wherever it is drawn, a session's end line and a turn's end line alike (operator
 * 2026-12-06): 끝남, 종료됨, 중단됨 for the operator's stop, or 차례 끊김 with `why` for a refusal (오류, 사용 한도).
 */
export function useEndParts(end: Pick<SessionEnd, "stopped" | "reason">): { word: string; why: string | null } {
  const { t } = useInterfaceTranslation();
  const state = endState(end);
  if (state === "done") return { word: t("conversation.end.done"), why: null };
  if (state === "exited") return { word: t("conversation.end.exited"), why: null };
  if (end.reason === "interrupted") return { word: t("conversation.end.interrupted"), why: null };
  const why = end.reason !== null && Object.hasOwn(REASON, end.reason) ? t(REASON[end.reason as keyof typeof REASON]) : null;
  return { word: t("conversation.end.cut"), why };
}

/** `useEndParts` as one caption: `중단됨`, `차례 끊김 · 사용 한도`. */
export function useEndWords(end: Pick<SessionEnd, "stopped" | "reason">): string {
  const { word, why } = useEndParts(end);
  return why === null ? word : `${word} · ${why}`;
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
