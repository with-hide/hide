import { cloneElement, isValidElement, type ReactNode } from "react";
import { useInterfaceTranslation } from "../i18n/client";
import { cn } from "../lib/utils";
import type { ToolWork } from "../snapshot";
import { Badge } from "./ui/badge";
import { BotFace } from "./bot-mark";
import { Hint } from "./ui/tooltip";

/**
 * The connection that started this work (PRD hide-external-control B31, D-15; external-connections D-12): its
 * name, cut short, after the title of the agent's pane head and its ⌘K result, and of the mission its agent
 * conducts, on the mission's row and map head. It names where the work came from and owns nothing: every
 * connection's work is the operator's.
 */
export function ToolMark({ tool, className }: { tool: ToolWork | undefined; className?: string }) {
  const { t } = useInterfaceTranslation();
  if (!tool) return null;
  const label = t("common.tool.started", { name: tool.name });
  return (
    <Hint label={label}>
      <Badge variant="outline" className={cn("min-w-0 shrink", className)} aria-label={label} data-tool-mark={tool.connection}>
        <BotFace name={tool.name} size="line" />
        <span className="min-w-0 truncate">{tool.name}</span>
      </Badge>
    </Hint>
  );
}

/**
 * The same name where a sidebar row's first line has no room for the badge (the 태스크 list's and the projects
 * list's rows, operator decision 2026-11-14): muted words where the row's project stands on its third line
 * (mission-132 ②), and leading a line elsewhere, `nightly · …`.
 */
export function ToolLabel({ tool, separated = true, className }: { tool: ToolWork | undefined; /** Ends in `·` before the words it leads; a row's third line sets it apart by its gap instead. */ separated?: boolean; className?: string }) {
  const { t } = useInterfaceTranslation();
  if (!tool) return null;
  const label = t("common.tool.started", { name: tool.name });
  return (
    <span className={cn("flex min-w-0 max-w-2/5 shrink-0 items-center gap-xs text-muted-foreground", className)} title={label}>
      <BotFace name={tool.name} size="line" />
      <span className="min-w-0 truncate" data-tool-mark={tool.connection}>{tool.name}</span>
      {separated ? <span aria-hidden="true">·</span> : null}
    </span>
  );
}

/**
 * A line that leads with the starter's name where a connection started the work (`ToolLabel`): the sidebar's row, and
 * the Overview's `나를 기다리는 것` card and graph node of a tool's agent that reached the operator (together
 * check, operator decision 2026-11-14). With no starter to name, the line stands
 * alone and unwrapped. `className` is the line's in both cases, so its caller decides it once: it goes on the
 * wrapper when the name leads, and on the line itself when it stands alone.
 */
export function ToolLed({ tool, className, children }: { tool: ToolWork | undefined; className?: string; children: ReactNode }) {
  if (!tool) {
    if (!className || !isValidElement<{ className?: string }>(children)) return <>{children}</>;
    return cloneElement(children, { className: cn(children.props.className, className) });
  }
  return (
    <span className={cn("flex min-w-0 items-baseline gap-xs", className)} data-tool-line={tool.connection}>
      <ToolLabel tool={tool} />
      <span className="flex min-w-0 flex-1 flex-col">{children}</span>
    </span>
  );
}
