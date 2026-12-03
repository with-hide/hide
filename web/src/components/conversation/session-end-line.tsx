// Hide's line for a delegated session that ended its turn without a word to its parent (operator decision 2026-12-03,
// option A): a fact, not a message, so it reads as a divider between messages: the end's mark, the session, how it
// ended and when, and a thin rule to the edge. A thread in Desk, a pane's conversation and the phone draw it the same;
// the screen hands in the session's name, which opens that session.

import type { ReactNode } from "react";
import type { SessionEnd } from "../../desk";
import { formatDateTime } from "../../i18n/format";
import { requireInterfaceLanguage } from "../../i18n/locale";
import { useInterfaceTranslation } from "../../i18n/translator";
import { cn } from "../../lib/utils";

const REASON = {
  interrupted: "conversation.end.reason.interrupted",
  error: "conversation.end.reason.error",
  limit: "conversation.end.reason.limit",
} as const;

/**
 * ✓ for a turn that finished, ■ for one that stopped; then the session (`name`, the screen's own chip, else the name
 * Hide wrote), 끝남, 멈춤 with why (중단됨, 오류, 사용 한도) or 종료됨 for a program that ended mid-turn, and the time
 * where Hide knows it.
 */
export function SessionEndLine({ end, name }: { end: SessionEnd; name?: ReactNode }) {
  const { t, i18n } = useInterfaceTranslation();
  const exited = end.stopped && end.reason === "exited";
  const word = !end.stopped ? t("conversation.end.done") : exited ? t("conversation.end.exited") : t("conversation.end.stopped");
  const reason = end.stopped && end.reason !== null && Object.hasOwn(REASON, end.reason) ? t(REASON[end.reason as keyof typeof REASON]) : null;
  const time = end.atMs === null ? null : formatDateTime(requireInterfaceLanguage(i18n.language), end.atMs, { hour: "2-digit", minute: "2-digit", hourCycle: "h23" });
  return (
    <p className="flex min-w-0 items-center gap-sm text-caption text-muted-foreground" data-conversation-end={exited ? "exited" : end.stopped ? "stopped" : "done"}>
      <span aria-hidden="true" className={cn("w-(--size-icon) shrink-0 text-center", end.stopped ? "text-destructive" : "text-success")}>{end.stopped ? "■" : "✓"}</span>
      <span className="min-w-0 max-w-1/2 shrink truncate" data-end-session="true">{name ?? end.session.name}</span>
      <span className="shrink-0" data-end-words="true">{[word, reason, time].filter((part) => part !== null).join(" · ")}</span>
      <span aria-hidden="true" className="h-(--size-hairline) min-w-(--size-icon) flex-1 bg-border" />
    </p>
  );
}
