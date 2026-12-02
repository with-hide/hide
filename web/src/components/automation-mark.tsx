import { ClockIcon, RepeatIcon } from "lucide-react";
import { cn } from "../lib/utils";

/** Whose run a row is when an automation started it: a repeating automation's (the repeat arrow) or a once one's (a clock). */
export type AutomationBadge = "repeat" | "once";

/**
 * An automation's mark, the Automations screen's own (`↻` muted, `◷` in the
 * once colour): who started a row when an automation did, drawn where an
 * agent's logo stands, as the Hide AI owl and a profile's letter are. Alone
 * it stands in the logo's place: an automation's own row, a run's row while
 * logos are hidden, the Overview's and the phone's automation lines; as a
 * `badge` it sits on a shown logo's lower-right corner. The status mark beside
 * it stays the one dot every row draws (operator decision 2026-12-02, which
 * moved it out of the status badge). Decorative: the row's words name the
 * automation.
 */
export function AutomationMark({ kind = "repeat", badge = false, className }: { kind?: AutomationBadge; badge?: boolean; className?: string }) {
  const Icon = kind === "once" ? ClockIcon : RepeatIcon;
  const tone = kind === "once" ? "text-automation-once" : "text-muted-foreground";
  if (!badge) return <Icon aria-hidden="true" data-automation-mark={kind} className={cn("size-(--size-agent-badge-compact) shrink-0", tone, className)} />;
  return (
    <span
      aria-hidden="true"
      data-automation-mark={kind}
      className={cn("pointer-events-none absolute -right-(--size-hairline) -bottom-(--size-hairline) flex size-(--size-hide-badge) items-center justify-center rounded-xs bg-raised ring-1 ring-border", tone, className)}
    >
      <Icon className="size-(--size-hide-badge-mark)" />
    </span>
  );
}
