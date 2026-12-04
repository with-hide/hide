// A clock time on a Hide Bot post or message (Doop page `가독성 (Slack처럼) 12-03`: every time in mono figures), or,
// within a line of words such as a post's reply bar, in that line's own type with tabular figures, so it sits on the
// line's centre with its neighbours (operator 2026-12-04).

import { formatDateTime } from "../../i18n/format";
import { useInterfaceTranslation } from "../../i18n/translator";
import { requireInterfaceLanguage } from "../../i18n/locale";
import { cn } from "../../lib/utils";

/** A clock time in the operator's language; `inline`, in the type of the line it stands in. */
export function ThreadClock({ at, inline = false, className }: { at: number; inline?: boolean; className?: string }) {
  const { i18n } = useInterfaceTranslation();
  return <time className={cn("shrink-0 tabular-nums text-muted-foreground", !inline && "font-mono text-micro", className)} data-clock-inline={inline ? "true" : undefined} dateTime={new Date(at).toISOString()}>{formatDateTime(requireInterfaceLanguage(i18n.language), at, { hour: "2-digit", minute: "2-digit", hour12: false })}</time>;
}
