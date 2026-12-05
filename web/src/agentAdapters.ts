// Read the generated Rust contract. No agent support table lives here.
import contract from "../../contracts/agent-adapters.json";
import type { AgentCopy } from "./snapshot";

export const AGENT_ADAPTERS = contract;

let copies = new Map<string, AgentCopy>();

/** The operator's copies of built-in agents as the core last read them (`status.agent_definitions.copies`, a phone's `agents` frame), each named by its own definition; one hand-over, which replaces the whole set. */
export function setAgentCopies(list: readonly AgentCopy[] | undefined) {
  copies = new Map((list ?? []).map((copy) => [copy.id.toLowerCase(), copy]));
}

/** The built-in agent's own row of the adapter contract, by its id or an alias: a copy has none, so what starts or resumes an agent never starts its base in a copy's place (ADR 0018). */
export function builtinAgentAdapter(id: string) {
  const normalized = id.trim().toLowerCase();
  return AGENT_ADAPTERS.find((row) => row.id === normalized || row.aliases.some((alias) => alias === normalized));
}

/** The adapter of the runtime agent `id` speaks: a copy's base's, every other agent's own (`hide_agent_adapter::adapter`). */
export function agentAdapter(id: string) {
  return builtinAgentAdapter(copies.get(id.trim().toLowerCase())?.based_on ?? id);
}

/** The agent's product name for a tooltip, label or accessible name ("Claude Code", "Codex"): a copy's own definition name, the adapter's label, or the engine kind as sent when Hide has no adapter for it. */
export function agentProductName(kind: string): string;
export function agentProductName(kind: string | null | undefined): string | null;
export function agentProductName(kind: string | null | undefined): string | null {
  return kind == null ? null : (copies.get(kind.trim().toLowerCase())?.name ?? agentAdapter(kind)?.label ?? kind);
}

/** The line that signs agent `id` in, run in a terminal, from its definition (`[sign_in]`); null where it declares none. The one place the adapter contract's `sign_in` is read. */
export function agentSignIn(id: string): string | null {
  return agentAdapter(id)?.sign_in ?? null;
}
