// What the Agents tab shows for each machine (PRD settings-cleanup D-06 to
// D-13, B8 to B20, B67): the supported agents in the kit's order, which
// of them the machine has, and the one line each row owes the operator. Every
// value is the kit snapshot's; nothing here decides what an agent supports.

import { AGENT_ADAPTERS, agentAdapter } from "../agentAdapters";
import type { AgentUpdate, Device, KitAgent, KitPiece, RemoteStatus } from "../snapshot";
import { deviceState } from "../settings";
import { hostBridge } from "../host";
import { listedDevices } from "../pairing";

/** The supported order and trusted vendor links come from this build's contract. */
export const SUPPORTED_AGENTS = AGENT_ADAPTERS.map((row) => row.id);

export function docsUrl(agentId: string): string | null {
  return agentAdapter(agentId)?.doc_url ?? null;
}

export function installDocUrl(agentId: string): string | null {
  return agentAdapter(agentId)?.install_url ?? null;
}

/**
 * The supported agents of one machine in the supported order. An older
 * helper that still lists agents Hide dropped shows none of them: the list is
 * the supported set, whatever a machine reports.
 */
export function supportedAgents(agents: readonly KitAgent[] | undefined): KitAgent[] {
  const byId = new Map((agents ?? []).map((agent) => [agent.id, agent]));
  return AGENT_ADAPTERS.flatMap((row) => {
    const agent = byId.get(row.id);
    return agent ? [{ ...agent, label: row.label }] : [];
  });
}

/**
 * Whether the machine has the agent: its program was found (D-07, B9). An
 * agent the operator switched on, whose program then went away, keeps its row
 * and its switch so it can be turned off. An agent that is on only because
 * Claude Code, Codex and agy are on by default is not kept: its program is not
 * there, so it is not installed (`chosen` is the record holding the
 * operator's own choice).
 */
export function agentInstalled(agent: KitAgent): boolean {
  return agent.availability !== "not_installed" || (agent.enabled && agent.chosen === true);
}

/**
 * An agent installed on the machine with nothing Hide can attach to on its
 * system (the kit's `unsupported_system`): it has no switch and no install
 * link, and says which system it is not on yet (PRD first-run-onboarding
 * D-25, B49).
 */
export function agentUnsupportedHere(agent: KitAgent): boolean {
  return agent.availability === "unsupported_system";
}

/**
 * Whether the agent's row offers 사용 한도 무시: an agent whose weekly usage
 * Hide reads, on the core's machine, whose accounts alone it reads.
 */
export function usageLimitOffered(device: Pick<Device, "kind">, agentId: string): boolean {
  return device.kind !== "remote" && agentAdapter(agentId)?.usage.limits.weekly.support === "supported";
}

/** A system's name as people say it, from `process.platform` or a device helper's `macos aarch64`; null when unknown. */
export function systemName(platform: string | null | undefined): string | null {
  if (!platform) return null;
  if (/mac|darwin/i.test(platform)) return "macOS";
  if (/win/i.test(platform)) return "Windows";
  if (/linux/i.test(platform)) return "Linux";
  return null;
}

/** The system a machine runs: a device's as its helper reported it, this machine's as the window it is shown in runs on. */
export function machineSystem(device: Pick<Device, "kind" | "host"> | null | undefined): string | null {
  if (device?.host?.platform) return systemName(device.host.platform);
  if (device && device.kind === "remote") return null;
  const bridge = hostBridge();
  if (bridge) return systemName(bridge.platform);
  return typeof navigator === "undefined" ? null : systemName(navigator.platform || navigator.userAgent);
}

/** One machine of the switch at the top of the tab: This Mac first, then each device in the Devices order. */
export type AgentMachine = {
  device: Device;
  installed: KitAgent[];
  notInstalled: KitAgent[];
  /**
   * Why the machine shows no list (B11): its kit does not run, the device is
   * still connecting, was switched off in Devices, or cannot be reached. The
   * words are the Devices tab's own (`deviceState`), so the tabs cannot disagree.
   */
  blocked: "unreachable" | "connecting" | "disabled" | "unavailable" | null;
  /** The kit has not answered for this machine yet, or a read the core asked is under way. */
  unread: boolean;
  /**
   * The machine's kit answered and no read runs, but it listed no agent: a
   * pass that could not run (an account another Hide held, a retirement it
   * refused) says nothing about them, so the tab says so and offers Check
   * again rather than wait for a read nobody asked.
   */
  unlisted: boolean;
};

/**
 * The machines whose agents this Settings holds: this computer and the
 * devices it runs. A paired machine runs its own Hide and keeps its own
 * Settings (PRD device-connect-iroh, Settings per machine), so it is none of
 * them.
 */
export function agentMachines(devices: readonly Device[], remote?: readonly RemoteStatus[]): AgentMachine[] {
  return listedDevices(devices).map((device) => {
    const kit = device.kit;
    const agents = supportedAgents(kit?.agents);
    // A device that is not ready answers nothing, so its last list is not a fact to act on (B11).
    const { state } = deviceState(device, remote?.find((row) => row.target_id === device.id));
    const gone = state === "connecting" || state === "disabled" ? state : state === "unavailable" ? "unreachable" : null;
    const silent = agents.length === 0 && !kit?.unavailable;
    const reading = kit?.busy === true || kit?.checking === true || (kit?.components.length ?? 0) === 0;
    return {
      device,
      installed: agents.filter(agentInstalled),
      notInstalled: agents.filter((agent) => !agentInstalled(agent)),
      blocked: gone ?? (kit?.unavailable ? "unavailable" : null),
      unread: silent && reading,
      unlisted: silent && !reading,
    };
  });
}

/**
 * What Check again says when the machine's last read failed (B10): the core
 * sends a code, never prose, and a code this build does not know reads as the
 * general line (the cause is in the diagnostic log, B68).
 */
export function checkFailedReason(code: string): "agents.checkReason.unreachable" | "agents.checkReason.timed_out" | "agents.checkReason.failed" {
  if (code === "unreachable") return "agents.checkReason.unreachable";
  if (code === "timed_out") return "agents.checkReason.timed_out";
  return "agents.checkReason.failed";
}

/**
 * An agent's piece by name; the hook piece is named by what the contract says it is: Pi's and omp's is an
 * extension. The page shows no piece's name: it names one only in a problem's hover detail.
 */
export type AgentPart = "skill" | "hook" | "extension";

export type AgentProblem = { part: AgentPart; piece: KitPiece };

export function hookPart(agent: KitAgent): "hook" | "extension" {
  return agentAdapter(agent.id)?.hook_kind === "extension" ? "extension" : "hook";
}

/** The pieces of one agent that a Reinstall would repair, the failed ones first (B13, B20). */
export function agentProblems(agent: KitAgent): AgentProblem[] {
  if (!agent.enabled) return [];
  const pieces: AgentProblem[] = [{ part: "skill", piece: agent.skill }];
  if (agent.hook) pieces.push({ part: hookPart(agent), piece: agent.hook });
  const broken = pieces.filter(({ piece }) => piece.repairs);
  return [...broken.filter(({ piece }) => piece.state === "failed"), ...broken.filter(({ piece }) => piece.state !== "failed")];
}

/**
 * An agent that is on whose copy is older than Hide's minimum: the update the kit says it needs, or, from a helper
 * that predates `update`, the refused piece whose why names the minimum. Reinstall is never offered for it, since it
 * would be refused again (docs/agent-hooks.md, Updating an agent that is too old).
 */
export type AgentTooOld = { update: AgentUpdate } | { update: null; piece: KitPiece };

export function agentTooOld(agent: KitAgent): AgentTooOld | null {
  if (!agent.enabled) return null;
  if (agent.update) return { update: agent.update };
  const piece = [agent.skill, agent.hook].find((row): row is KitPiece => row?.why?.cause === "update_agent");
  return piece ? { update: null, piece } : null;
}

/**
 * Why Hide could not put an agent's hook in, for an agent that is on and found: the agent has not made its
 * configuration folder yet, or a file of that name is not Hide's (Pi's and omp's extension). It is no repair, so
 * it is a quiet line without Reinstall, and an agent whose program is gone says that elsewhere.
 */
export function agentHookWait(agent: KitAgent): AgentProblem | null {
  if (!agent.enabled || agent.availability !== "available") return null;
  const hook = agent.hook;
  if (hook?.state !== "absent" || !hook.why) return null;
  return { part: hookPart(agent), piece: hook };
}

/**
 * A switched-off agent whose removal did not finish: something of Hide's is
 * still there, and its row says so instead of reading Off (B14).
 */
export function agentLeftover(agent: KitAgent): KitPiece | null {
  if (agent.enabled) return null;
  return [agent.skill, agent.hook].find((piece): piece is KitPiece => piece?.state === "failed") ?? null;
}

/**
 * The status an agent that is on wears (B16, B19): how many of its sessions
 * run now, and nothing when it has none, since a healthy agent says nothing. A
 * Basic agent, one that is off and one whose sessions were not read yet wear none.
 */
export type AgentStatus = { kind: "none" } | { kind: "sessions"; count: number };

export function agentStatus(agent: KitAgent): AgentStatus {
  // An agent whose program is gone has no sessions (B9).
  if (!agent.enabled || agent.partial || !agent.sessions || agent.availability !== "available") return { kind: "none" };
  return { kind: "sessions", count: agent.sessions };
}

/**
 * What Settings › Agents › 권한 offers for an agent: the program and the
 * options a full-access start adds, from the adapter's declaration; `asks`
 * false for an agent with no permission question (Pi), and null for one Hide
 * does not start.
 */
export type PermissionOffer = { program: string; fullAccess: string[]; asks: boolean };

export function permissionOffer(agentId: string): PermissionOffer | null {
  const adapter = agentAdapter(agentId);
  if (!adapter?.full_access) return null;
  // The first option is the one that turns the questions off; the rest only keep the CLI from stopping
  // to confirm it (Claude's warning setting), so the row names the first and leaves the rest to the start.
  const [shown] = adapter.full_access;
  return { program: adapter.program, fullAccess: shown ? [...shown] : [], asks: adapter.full_access.length > 0 };
}

/** One argument as a shell reads it back: bare when it is plain, single-quoted otherwise. */
function shellWord(word: string): string {
  return /^[A-Za-z0-9_@%+=:,./-]+$/.test(word) ? word : `'${word.replaceAll("'", `'\\''`)}'`;
}

/**
 * The options a start adds after the program for this choice, as the row shows them: for full access
 * the option that turns the questions off, quoted as a shell would need it.
 */
export function permissionOptions(offer: PermissionOffer, permission: { mode: string; text?: string }): string {
  if (permission.mode === "full") return offer.fullAccess.map(shellWord).join(" ");
  if (permission.mode === "custom") return permission.text ?? "";
  return "";
}
