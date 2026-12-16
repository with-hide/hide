// A clock time on a Hide Bot post or message (Doop page `가독성 (Slack처럼) 12-03`: every time in mono figures), the
// same time in the words of a rail node, and how long ago in the words of a reply bar.

import { useMemo } from "react";
import { formatDateTime } from "../../i18n/format";
import { sameDay } from "../../deskThreads";
import { formatElapsed, useAgo, useClockText } from "../elapsed";
import { useInterfaceTranslation } from "../../i18n/translator";
import { requireInterfaceLanguage } from "../../i18n/locale";
import { cn } from "../../lib/utils";

/** A clock time in the operator's language, as words: `06:15`. */
export function useClockWords(at: number): string {
  const { i18n } = useInterfaceTranslation();
  return formatDateTime(requireInterfaceLanguage(i18n.language), at, { hour: "2-digit", minute: "2-digit", hour12: false });
}

/** A clock time in the operator's language, in mono figures. */
export function ThreadClock({ at, className }: { at: number; className?: string }) {
  return <time className={cn("shrink-0 font-mono text-micro tabular-nums text-muted-foreground", className)} dateTime={new Date(at).toISOString()}>{useClockWords(at)}</time>;
}

/** A clock time as the operator's language says it aloud, `오후 2:14`, in the face around it: the small ask window's (Doop 리디자인 ②). */
export function DayClock({ at }: { at: number }) {
  const { i18n } = useInterfaceTranslation();
  return <time className="shrink-0 text-muted-foreground" dateTime={new Date(at).toISOString()}>{formatDateTime(requireInterfaceLanguage(i18n.language), at, { hour: "numeric", minute: "2-digit" })}</time>;
}

/**
 * A clock time in the words around it, in their face and colour: a rail node's time (`· 답장 · 06:15`), which reads as
 * part of its line rather than a column of figures.
 */
export function ClockWords({ at }: { at: number }) {
  return <time className="shrink-0" dateTime={new Date(at).toISOString()}>{useClockWords(at)}</time>;
}

/**
 * How long ago, in the words around it, as `ClockWords` reads: a reply bar's (`답글 1 · 12분 전`, operator 2026-12-06), so
 * a reply from three days ago does not read as today's. It moves on with the window's clock, and its hover title is
 * the exact date and time.
 */
export function AgoWords({ at }: { at: number }) {
  const { i18n } = useInterfaceTranslation();
  const exact = formatDateTime(requireInterfaceLanguage(i18n.language), at, { dateStyle: "medium", timeStyle: "short" });
  return <time className="shrink-0" dateTime={new Date(at).toISOString()} title={exact}>{useAgo(at)}</time>;
}

/** A thread's right edge. A live turn counts from its start even across midnight. */
export function ThreadTime({ at, running = false }: { at: number; running?: boolean }) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  const next = new Date(at);
  next.setDate(next.getDate() + 1);
  const date = useMemo(() => formatDateTime(language, at, { month: "short", day: "numeric" }), [language, at]);
  const exact = useMemo(() => formatDateTime(language, at, { dateStyle: "medium", timeStyle: "short" }), [language, at]);
  const words = useClockText((now) => {
    if (running) return formatElapsed(language, now - at);
    if (now - at < 60_000) return t("mobileSetup.justNow");
    if (sameDay(at, now)) return formatElapsed(language, now - at);
    return sameDay(next.getTime(), now) ? t("desk.talk.yesterday") : date;
  });
  return <time dateTime={new Date(at).toISOString()} title={exact}>{words}</time>;
}
