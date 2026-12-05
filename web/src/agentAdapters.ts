// Read the generated Rust contract. No agent support table lives here.
import contract from "../../contracts/agent-adapters.json";

export const AGENT_ADAPTERS = contract;

export function agentAdapter(id: string) {
  const normalized = id.trim().toLowerCase();
  return AGENT_ADAPTERS.find((row) => row.id === normalized || row.aliases.some((alias) => alias === normalized));
}

let copyNames = new Map<string, string>();

/** The operator's copies of built-in agents as the core last read them (`status.agent_definitions.copies`), whose own definitions name them; the snapshot's one hand-over, which replaces the whole set. */
export function setAgentCopies(copies: readonly { id: string; name: string }[] | undefined) {
  copyNames = new Map((copies ?? []).map((copy) => [copy.id.toLowerCase(), copy.name]));
}

/** The agent's product name for a tooltip, label or accessible name ("Claude Code", "Codex"): a copy's own definition name, the adapter's label, or the engine kind as sent when Hide has no adapter for it. */
export function agentProductName(kind: string): string;
export function agentProductName(kind: string | null | undefined): string | null;
export function agentProductName(kind: string | null | undefined): string | null {
  return kind == null ? null : (copyNames.get(kind.trim().toLowerCase()) ?? agentAdapter(kind)?.label ?? kind);
}

/** The line that signs agent `id` in, run in a terminal, from its definition (`[sign_in]`); null where it declares none. The one place the adapter contract's `sign_in` is read. */
export function agentSignIn(id: string): string | null {
  return agentAdapter(id)?.sign_in ?? null;
}
