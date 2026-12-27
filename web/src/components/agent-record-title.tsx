import type { ReactNode } from "react";
import { useInterfaceTranslation } from "../i18n/client";
import type { AgentRow } from "../snapshot";
import { recordPending, recordWords } from "../agentRow";
import { cn } from "../lib/utils";

/**
 * The same short history provenance on every shared agent row. A title whose
 * connection is not confirmed is only dimmed, since every restored row checks
 * at launch and the worker retries on its own; the hint and accessible names
 * carry the connection words. `beside` stands right after the title in the room
 * the title leaves, so it is cut to nothing before the title loses a letter.
 */
export function AgentRecordTitle({ agent, className, beside }: { agent: AgentRow; className?: string; beside?: ReactNode }) {
  const { t } = useInterfaceTranslation();
  const pending = recordPending(agent);
  return <span className={cn("flex min-w-0 flex-1 items-center", beside && "gap-xs")} title={[recordWords(t, agent), agent.record_summary].filter(Boolean).join("\n") || undefined}>
    <span className={cn("min-w-0 truncate", !beside && "flex-1", className, pending && "opacity-(--opacity-dimmed)")} data-agent-title="true" data-record-connection={pending ? agent.record_connection : undefined}>{agent.identity_label}</span>
    {beside ? <span className="flex min-w-0 flex-1">{beside}</span> : null}
  </span>;
}
