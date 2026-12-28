// The first-run wizard's rules (PRD first-run-onboarding); `FirstRunWizard.tsx`
// draws them. Which step is on screen is the core's (`ui_state.first_run`);
// everything here reads the snapshot and decides nothing the core owns.

import { AGENT_ADAPTERS, agentAdapter } from "./agentAdapters";
import type { ProviderKind } from "./agentPicker";
import type { NotificationPermission } from "./host";
import { FIRST_RUN_VERSION, type AgentUpdate, type AiProvider, type FirstRunStep, type MachineProfiles, type Kit, type KitAgent, type KitPiece, type KitWhy, type SnapshotRest } from "./snapshot";

/** The desktop route includes saved devices; a browser tab has its first step alone. */
export type WizardStep = Exclude<FirstRunStep, "done">;

/**
 * Failed or unread discovery has its own retry step; only a complete read that found nothing skips it, so a list cut
 * at a bound keeps the step (the core's `first_run_has_devices` holds the same rule).
 */
export function wizardSteps(profiles: MachineProfiles | undefined): readonly WizardStep[] {
  return profiles?.state === "ready" && profiles.profiles.length === 0 && !profiles.truncated
    ? ["agents", "notifications", "project"]
    : ["agents", "devices", "notifications", "project"];
}

/**
 * The step the first-run wizard shows, or null when it does not show: a Mac
 * that was never asked, a wizard that ended, progress saved by another flow
 * version, or, in a browser tab, any step past the first, which only the
 * desktop app has.
 */
export function firstRunStep(rest: SnapshotRest | null, desktop: boolean): WizardStep | null {
  const run = rest?.ui_state?.first_run;
  if (!run || run.version !== FIRST_RUN_VERSION || run.step === "done") return null;
  const step = run.step;
  // A browser tab's wizard is the agent step alone.
  if (!desktop) return step === "agents" ? "agents" : null;
  return step;
}

/** Whether the step waits for agent `id`'s sign-in and shows it (D-06), as its definition says (`[sign_in] checked`); the others can only say they are installed. */
const signInChecked = (id: string): boolean => agentAdapter(id)?.sign_in_checked ?? false;

/** What a tile says under the agent's name (B8, B9, B49). */
export type TileStatus = "checking" | "ready" | "not_signed_in" | "installed" | "not_installed" | "unsupported" | "update_needed";

export function tileStatus(agent: KitAgent, providers: readonly AiProvider[] | undefined): TileStatus {
  if (agent.availability === "unsupported_system") return "unsupported";
  if (agent.availability !== "available") return "not_installed";
  // Its copy is older than Hide's minimum: the tile stays a switch, on as chosen, and says so; the update installs it.
  if (agent.update) return "update_needed";
  if (!signInChecked(agent.id)) return "installed";
  const provider = providers?.find((row) => row.agent === agent.id);
  if (!provider || provider.state === "unread") return "checking";
  if (provider.state === "needs_login") return "not_signed_in";
  // A usage limit is an account that is signed in.
  if (provider.state === "ready" || provider.state === "usage_limited") return "ready";
  return "installed";
}

/** The agents a tile marks as needing an update, in the tiles' order, each with what updates it. */
export function agentsToUpdate(agents: readonly KitAgent[]): (KitAgent & { update: AgentUpdate })[] {
  return agents.filter((agent): agent is KitAgent & { update: AgentUpdate } => agent.availability === "available" && agent.update != null);
}

/** The kit listed its agents and none is installed here: the step says so and links the two it names (B9). An empty list is a kit that has not listed them. */
export function noAgentInstalled(agents: readonly KitAgent[]): boolean {
  return agents.length > 0 && agents.every((agent) => agent.availability !== "available");
}

export const SUGGESTED_INSTALLS = ["claude-code", "codex"] as const;

/** One place under What changes: the path Hide writes and the agents it writes it for, with no piece named (B11). */
export type ChangeRow = { path: string; labels: string[] };

/**
 * The account home, read from the places the kit reports: every one sits in a
 * dot folder directly under it (`~/.claude`, `~/.codex`, `~/.config`,
 * `~/.local`), so what comes before the first dot folder is the home on every
 * system. Null when no place says.
 */
export function accountHome(locations: readonly string[]): string | null {
  for (const location of locations) {
    const match = /^(.+?)[\\/]\.[^\\/]/.exec(location);
    if (match?.[1]) return match[1];
  }
  return null;
}

/** `path` with the account `home` written as `~`, on every system (D-26); a path outside it as it is. */
export function underHome(path: string, home: string | null): string {
  if (!home) return path;
  if (path === home) return "~";
  const rest = path.slice(home.length);
  return path.startsWith(home) && (rest.startsWith("/") || rest.startsWith("\\")) ? `~${rest}` : path;
}

/**
 * What Continue changes on this Mac: for each agent left on, the files and
 * folders its pieces are written to (the hook file or its plugin or
 * extension, with the settings that turn it on, the skill), one row per place, so a skill
 * folder agents share is one row naming them all; then the `hide` command's
 * link. Each place is where the kit reports it, with the account home as `~`
 * (B11, D-26). A piece the agent does not have here (`absent`) writes nothing.
 */
export function whatChanges(agents: readonly KitAgent[], on: ReadonlySet<string>, kit: Kit | null | undefined): { rows: ChangeRow[]; cli: string | null } {
  const rows: ChangeRow[] = [];
  const cli = kit?.components.find((component) => component.id === "cli")?.location ?? null;
  const home = accountHome([...agents.flatMap((agent) => [agent.hook?.location, agent.skill?.location]), cli].filter((location): location is string => !!location));
  for (const agent of agents) {
    if (!on.has(agent.id)) continue;
    const pieces: (KitPiece | null | undefined)[] = [agent.hook, agent.skill];
    for (const piece of pieces) {
      if (!piece || piece.state === "absent" || !piece.location) continue;
      for (const place of [piece.location, piece.settings]) {
        if (!place) continue;
        const path = underHome(place, home);
        const shared = rows.find((row) => row.path === path);
        if (shared) shared.labels.push(agent.label);
        else rows.push({ path, labels: [agent.label] });
      }
    }
  }
  return { rows, cli: cli === null ? null : underHome(cli, home) };
}

/** A chosen agent whose piece failed to go in, with the first reason the kit gave (B12). */
export type FailedAgent = { id: string; label: string; why: KitWhy | null };

/** The chosen agents that are on and have a failed piece: the step stays and names them (the core keeps it on the same rule). */
export function failedAgents(agents: readonly KitAgent[], chosen: readonly string[]): FailedAgent[] {
  return agents.flatMap((agent) => {
    if (!agent.enabled || !chosen.includes(agent.id)) return [];
    // A piece refused because the copy is too old is not a failure Try again fixes; the update installs it.
    const failed = [agent.hook, agent.skill].find((piece) => piece?.state === "failed" && piece.why?.cause !== "update_agent");
    return failed ? [{ id: agent.id, label: agent.label, why: failed.why ?? null }] : [];
  });
}

function startKind(id: string): ProviderKind | null {
  const row = AGENT_ADAPTERS.find((adapter) => adapter.id === id && adapter.can_start);
  return row ? (row.agent_cli as ProviderKind) : null;
}

/**
 * The agent the start panel opens on after the wizard's project (D-15): the
 * first agent that is on and signed in, in the order D-06 checks sign-in,
 * then the first agent that is on. With none on it is null, and no panel
 * opens: the empty Home's Start an agent is the way on (B28).
 */
export function firstStartAgent(agents: readonly KitAgent[], providers: readonly AiProvider[] | undefined): ProviderKind | null {
  const on = agents.filter((agent) => agent.enabled && agent.availability === "available" && startKind(agent.id) !== null);
  const signedIn = on.find((agent) => signInChecked(agent.id) && tileStatus(agent, providers) === "ready");
  const chosen = signedIn ?? on[0];
  return chosen ? startKind(chosen.id) : null;
}

/**
 * Whether the agent `kind` the start panel would run is one whose sign-in
 * Hide checks and that last read as signed out (B23); an agent Hide cannot
 * check, Terminal, or a sign-in not read yet says nothing (D-06).
 */
export function notSignedIn(kind: ProviderKind | "terminal", providers: readonly AiProvider[] | undefined): boolean {
  const id = AGENT_ADAPTERS.find((adapter) => adapter.can_start && adapter.agent_cli === kind)?.id;
  if (!id || !signInChecked(id)) return false;
  return providers?.find((row) => row.agent === id)?.state === "needs_login";
}

/**
 * What the notification step and Settings > Notifications show (B14-B19, B30):
 * `off` before the operator turned it on, `reading` until the first answer
 * about the permission, `asking` while macOS's dialog waits for an answer,
 * `on`, `blocked` when macOS refuses, `unreadable` when Hide could not read
 * macOS's setting, `on_unchecked` where the system has no permission to read
 * (Windows, Linux), and `no_service` where nothing can be shown (a Linux
 * desktop with no notification service). On a Mac that already allows Hide
 * the wizard's step opens on `on` with the switch still off, and its Continue
 * turns the switch on (B16).
 */
export type NotificationState = "off" | "reading" | "asking" | "on" | "blocked" | "unreadable" | "on_unchecked" | "no_service";

export function notificationState(enabled: boolean, permission: NotificationPermission | null, place: "wizard" | "settings"): NotificationState {
  // A desktop with no notification service shows nothing whatever the switch says (D-24, B47, B48).
  if (permission === "no_service") return "no_service";
  if (permission === "unsupported") return enabled ? "on_unchecked" : "off";
  // macOS's refusal shows even with the switch off: turning it on would do nothing.
  if (permission === "denied") return "blocked";
  if (permission === "granted" && (enabled || place === "wizard")) return "on";
  if (!enabled) return "off";
  if (permission === null) return "reading";
  return permission === "not_determined" ? "asking" : "unreadable";
}

/** How often a screen showing the permission reads it again, so a change in System Settings shows within seconds (B16). */
export const PERMISSION_POLL_MS = 2000;

/** The id a notification about an agent carries, so its click and its withdrawal find it again. */
export const AGENT_NOTICE_PREFIX = "agent:";
