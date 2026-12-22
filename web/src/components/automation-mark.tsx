import { ZapIcon } from "lucide-react";
import { cn } from "../lib/utils";

/**
 * The one icon that says automation, wherever Hide says it (operator 2026-12-23): the sidebar's row, a bot room's tab, an
 * automation's name, a thread it keeps and the badge below. When one runs is said in words alone (`매일 09:00`,
 * `12-24(목) 09:00 · 한 번`), with no icon for repeating or once.
 */
export const AutomationIcon = ZapIcon;

/**
 * An automation's mark where an agent's logo stands, as the Hide AI owl and a
 * profile's letter are: an automation's own row, a run's row while logos are
 * hidden, the Overview's and the phone's automation lines. The status mark
 * beside it stays the one dot every row draws (operator decision 2026-12-02,
 * which moved it out of the status badge). Decorative: the row's words name
 * the automation.
 */
export function AutomationMark({ className }: { className?: string }) {
  return <AutomationIcon aria-hidden="true" data-automation-mark="true" className={cn("size-(--size-agent-badge-compact) shrink-0 text-muted-foreground", className)} />;
}

/**
 * The same bolt as a badge, on a filled disc so it reads at a corner's size: on a shown logo (`AgentMark`) and on a bot's
 * face (`AutomationBotFace`), which each place and size it.
 */
export function AutomationBadge({ className }: { className?: string }) {
  return (
    <span aria-hidden="true" data-automation-mark="badge" className={cn("pointer-events-none flex items-center justify-center rounded-full bg-foreground text-background", className)}>
      <AutomationIcon className="size-full fill-current p-(--size-hairline)" />
    </span>
  );
}
