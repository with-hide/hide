// A clock time on a Hide Bot post or message (Doop page `가독성 (Slack처럼) 12-03`: every time in mono figures), and
// the same time in the words of a rail node or a reply bar.

import { formatDateTime } from "../../i18n/format";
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

/**
 * A clock time in the words around it, in their face and colour: a rail node's time (`· 답장 · 06:15`) and a reply
 * bar's (`답글 1 · 09:53`, operator 2026-12-05), which read as part of their line rather than a column of figures.
 */
export function ClockWords({ at }: { at: number }) {
  return <time className="shrink-0" dateTime={new Date(at).toISOString()}>{useClockWords(at)}</time>;
}
