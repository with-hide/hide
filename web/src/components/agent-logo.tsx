import { agentAdapter } from "../agentAdapters";
import { agentLogo, monogram } from "../agentLogos";
import { cn } from "../lib/utils";

/**
 * An agent's official mark at row size (the first-run tile draws the same logo
 * larger), on the plate that keeps a dark mark readable in the dark theme.
 * Decorative: the name always sits beside it. An agent with no bundled mark
 * draws its monogram, never an invented logo (design 10); one a definition
 * file adds draws the picture its file names, else the neutral `>_` mark a
 * tab of plain shells wears (mission-164).
 */
export function AgentLogo({ agent, label, size = "default" }: { agent: string; label: string; size?: "default" | "sm" }) {
  const logo = agentLogo(agent);
  const known = agentAdapter(agent) !== undefined;
  return (
    <span aria-hidden="true" className={cn("flex shrink-0 items-center justify-center overflow-hidden rounded-sm", known || logo ? "bg-(--logo-plate)" : "bg-secondary", size === "sm" ? "size-(--size-icon)" : "size-(--size-icon-lg)")}>
      {logo ? (
        <img src={logo} alt="" className={cn("size-full object-contain", known && size === "default" && "p-xxs")} data-agent-logo={agent} />
      ) : known ? (
        <span className="font-mono text-caption font-semibold text-muted-foreground" data-agent-monogram={agent}>
          {monogram(label)}
        </span>
      ) : (
        <span className="font-mono text-caption text-subtle-foreground" data-agent-mark="neutral">
          {">_"}
        </span>
      )}
    </span>
  );
}
