// Read the generated Rust contract. No agent support table lives here.
import contract from "../../contracts/agent-adapters.json";
import type { AgentCopy } from "./snapshot";

export const AGENT_ADAPTERS = contract;

let copies = new Map<string, AgentCopy>();

/** The operator's copies of built-in agents as the core last read them (`status.agent_definitions.copies`, a phone's `agents` frame), each named by its own definition; one hand-over, which replaces the whole set. */
export function setAgentCopies(list: readonly AgentCopy[] | undefined) {
  copies = new Map((list ?? []).map((copy) => [copy.id.toLowerCase(), copy]));
}

/** The built-in agent's own row of the adapter contract, by its id or an alias: a copy has none, so what names or updates an agent never takes its base for it (ADR 0018). */
export function builtinAgentAdapter(id: string) {
  const normalized = id.trim().toLowerCase();
  return AGENT_ADAPTERS.find((row) => row.id === normalized || row.aliases.some((alias) => alias === normalized));
}

/** The adapter of the runtime agent `id` speaks: a copy's base's, every other agent's own (`hide_agent_adapter::adapter`). */
export function agentAdapter(id: string) {
  return builtinAgentAdapter(copies.get(id.trim().toLowerCase())?.based_on ?? id);
}

/** The copies Hide starts as agents of their own, whose files give each a folder (`start`), in the core's order. */
export function startedCopies(): readonly string[] {
  return [...copies.values()].filter((copy) => copy.start === "starts").map((copy) => copy.id);
}

/** The adapter Hide starts agent `id` by: a built-in agent's own, a copy's base's when Hide starts the copy, none for an agent Hide does not start (`hide_agent_adapter::start_adapter`). */
export function startAdapter(id: string) {
  const copy = copies.get(id.trim().toLowerCase());
  const row = builtinAgentAdapter(copy?.start === "starts" ? copy.based_on : id);
  return row?.can_start ? row : undefined;
}

/** The kind a start of agent `id` names: a built-in agent's CLI, or the copy itself; null for an agent Hide does not start (`hide_agent_adapter::start_kind`). */
export function startKind(id: string): string | null {
  const row = startAdapter(id);
  if (!row) return null;
  return builtinAgentAdapter(id) ? row.agent_cli : (copies.get(id.trim().toLowerCase())?.id ?? null);
}

/** The agent's product name for a tooltip, label or accessible name ("Claude Code", "Codex"): a copy's own definition name, the adapter's label, or the engine kind as sent when Hide has no adapter for it. */
export function agentProductName(kind: string): string;
export function agentProductName(kind: string | null | undefined): string | null;
export function agentProductName(kind: string | null | undefined): string | null {
  return kind == null ? null : (copies.get(kind.trim().toLowerCase())?.name ?? agentAdapter(kind)?.label ?? kind);
}

/** The agent's short name beside its mark in a conversation (`Claude`): a copy's own definition name, the adapter's picker label, or the kind as sent. */
export function agentShortName(kind: string): string {
  return builtinAgentAdapter(kind)?.picker_label ?? agentProductName(kind);
}

/** The line that signs agent `id` in, run in a terminal, from its definition (`[sign_in]`); null where it declares none. The one place the adapter contract's `sign_in` is read. */
export function agentSignIn(id: string): string | null {
  return agentAdapter(id)?.sign_in ?? null;
}
