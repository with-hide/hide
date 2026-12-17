import { agentMarkOf } from "./agentLogos";

/**
 * An agent's logo alone, read from its definition (`agentLogos.ts`): the
 * bundled logo, or the neutral terminal mark for a shell, an agent Hide does
 * not know and an agent with no logo. `AgentMark` draws it with
 * its badges, and a bot's face wears it at its corner (`BotFace`), so neither
 * of those two imports the other for it (review round 1, M1).
 */
export function AgentLogo({ kind, className = "" }: { kind: string | null | undefined; className?: string }) {
  const mark = agentMarkOf(kind);
  if (mark?.logo) {
    return (
      <img
        src={mark.logo}
        alt=""
        aria-hidden="true"
        data-agent-mark={mark.id}
        className={`h-[var(--size-agent-badge-compact)] w-[var(--size-agent-badge-compact)] shrink-0 rounded-xs object-contain ${mark.plated ? "bg-(--logo-plate) p-xxs" : ""} ${className}`}
      />
    );
  }
  return (
    <span
      aria-hidden="true"
      data-agent-mark="neutral"
      className={`flex h-[var(--size-agent-badge-compact)] w-[var(--size-agent-badge-compact)] shrink-0 items-center justify-center rounded-xs bg-secondary font-mono text-micro text-subtle-foreground ${className}`}
    >
      {">_"}
    </span>
  );
}
