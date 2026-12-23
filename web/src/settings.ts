// The pure decisions behind the Settings sheet: what a row says about a value
// the core or the daemon reported, and what the copied diagnostics carry.
// Nothing here reads the store, so every rule is tested without a browser.

import { hostLook, isOtherHost, namedHost, offers, projectHost } from "./codeHost";
import { engineStateText } from "./coreError";
import type { TFunction } from "i18next";
import type { DaemonInfo } from "./store";
import type { MessageKey } from "./i18n/catalogs";
import type { AccentName } from "./theme";
import { kitWhyText } from "./kitWhy";
import type { AgentRow, CoreDiagnostic, Device, DeviceHost, DeviceProblem, EnvironmentStatus, GithubFailureCategory, GithubStatus, HostDeclaration, EngineStatus, KitComponent, KitProblem, KitRefusal, RemoteStatus, TaskSource, Workspace } from "./snapshot";
import { readsHere } from "./devices";
import { GH_REFUSAL_KEY, isGhRefusal } from "./githubFailure";
import { registeredName } from "./screenMachine";
import { redact } from "./redact";
import type { IssueSourceChoice } from "./generated/snapshot";

export type { IssueSourceChoice } from "./generated/snapshot";

type Translate = TFunction<"translation">;

export type SettingsTab = "general" | "notifications" | "usage" | "devices" | "shortcuts" | "agents" | "delegation" | "skills" | "hideAi" | "conductor" | "bots" | "github" | "labs" | "about" | "privacy";

/**
 * The Settings list, top to bottom (PRD settings-left-nav B2): the App group,
 * then the group this window's machine names (This Mac), then About and Privacy
 * apart at the foot. A group's name is a label, never a page.
 */
export const SETTINGS_GROUPS: readonly { id: "app" | "machine"; tabs: readonly SettingsTab[] }[] = [
  { id: "app", tabs: ["general", "notifications", "usage", "devices", "shortcuts"] },
  { id: "machine", tabs: ["agents", "delegation", "skills", "hideAi", "conductor", "bots", "github"] },
];

/** The list with Labs at the end of the App group where the page has something in it (`labsPage`), and without it anywhere else: an empty Labs is never shown. */
export function settingsGroups(labs: boolean): typeof SETTINGS_GROUPS {
  return labs ? SETTINGS_GROUPS.map((group) => (group.id === "app" ? { ...group, tabs: [...group.tabs, "labs"] } : group)) : SETTINGS_GROUPS;
}

/**
 * The Sleep idle agents choices, in the hours the core accepts; 12 hours is
 * the default, and Never sends null.
 */
export const SLEEP_AFTER_CHOICES: readonly { id: string; hours: number | null }[] = [
  { id: "never", hours: null },
  { id: "1", hours: 1 },
  { id: "2", hours: 2 },
  { id: "4", hours: 4 },
  { id: "12", hours: 12 },
  { id: "24", hours: 24 },
];

export function sleepAfterLabel(choice: (typeof SLEEP_AFTER_CHOICES)[number], t: Translate): string {
  if (choice.hours === null) return t("settings.sleep.never");
  return t("settings.sleep.hours", { count: choice.hours });
}

/** The chosen Sleep idle agents choice; a value this build does not offer reads as Never. */
export function sleepAfterChoice(hours: unknown): string {
  return SLEEP_AFTER_CHOICES.find((choice) => choice.hours !== null && choice.hours === hours)?.id ?? "never";
}

/** How many of this machine's agents sleep now (B3); another device's rows never sleep. */
export function sleepingCount(agents: readonly AgentRow[] | undefined, localId: string): number {
  return (agents ?? []).filter((agent) => agent.sleep && agent.device_id === localId).length;
}

/** What `gh` answered across this Mac's Git projects, General's GitHub row. */
export type GithubAccess = { state: "connected" } | { state: "failed"; category: GithubFailureCategory };

/** One code host's row of Settings › Remote repositories: its key, the declaration its reads carried, and how its reads stand. */
export type HostAccessRow = { key: string; declaration: HostDeclaration | null; access: GithubAccess | null };

/**
 * How each code host's reads stand on the core's machine, one row per host, so
 * one host's success never hides another's failure (docs/UI_BEHAVIOR.md,
 * Settings › Remote repositories). Only Git projects the core reads with its
 * own programs count (its own, or a node's that dials it, `readsHere`). GitHub
 * always has a row; another host has one once a project of it has been read.
 * A status without a declaration is GitHub's (a core before hosts, or a
 * project no host has answered for yet).
 */
export function hostAccessRows(workspaces: readonly Workspace[], devices: readonly Device[] | null | undefined): HostAccessRow[] {
  const byHost = new Map<string, { declaration: HostDeclaration | null; statuses: GithubStatus[] }>([[hostLook(null).key, { declaration: null, statuses: [] }]]);
  for (const workspace of workspaces) {
    if (!workspace.is_git || !readsHere(workspace, devices)) continue;
    for (const checkout of workspace.checkouts) {
      const status = checkout.github;
      if (!status) continue;
      const key = hostLook(status.host?.key).key;
      const entry = byHost.get(key) ?? { declaration: null, statuses: [] };
      entry.declaration ??= status.host ?? null;
      entry.statuses.push(status);
      byHost.set(key, entry);
    }
  }
  return [...byHost.entries()].map(([key, { declaration, statuses }]) => ({ key, declaration, access: githubAccess(statuses) }));
}

/**
 * Whether one host's reads work: connected once any of its projects last read
 * successfully, otherwise the failure its program itself gave, and null while
 * nothing has answered. A repository with no remote the host reads says
 * nothing about its program, and a refusal of the program itself (not
 * installed, not logged in) is the same for every repository, so it speaks
 * before a network one.
 */
export function githubAccess(statuses: readonly GithubStatus[]): GithubAccess | null {
  if (statuses.some((status) => status.last_success_at_unix_ms != null && !status.stale)) return { state: "connected" };
  const failure =
    statuses.find((status) => isGhRefusal(status.failure_category)) ??
    statuses.find((status) => status.failure_category != null && status.failure_category !== "no_github_remote");
  return failure?.failure_category ? { state: "failed", category: failure.failure_category } : null;
}

const GH_FAILURE_KEY: Partial<Record<GithubFailureCategory, MessageKey>> = {
  ...GH_REFUSAL_KEY,
  network_or_rate_limit: "issueSettings.readFailed",
};

/**
 * What the GitHub row's state says; a category this build does not know is
 * shown as the core named it. `coreMachine` is the core's machine when this
 * window runs on another one (`coreMachineAway`): the core reads GitHub with
 * that machine's `gh`, so a lapsed sign-in is named there (B15).
 */
export function githubAccessLine(access: GithubAccess, t: Translate, coreMachine: string | null = null, declaration: HostDeclaration | null = null): { text: string; tone: "ok" | "warn" } {
  if (access.state === "connected") return { text: t("common.connected"), tone: "ok" };
  const { program } = namedHost(declaration);
  // Another host's row reads as the approved mockup draws it; GitHub's keeps its own words.
  if (access.category === "not_logged_in" && isOtherHost(declaration)) return { text: coreMachine ? t("settings.signInNeededOn", { machine: coreMachine }) : t("settings.signInNeeded"), tone: "warn" };
  if (access.category === "not_logged_in" && coreMachine) return { text: t("issueSettings.ghNotLoggedInOn", { machine: coreMachine, program }), tone: "warn" };
  const key = GH_FAILURE_KEY[access.category];
  return { text: key ? t(key, { program }) : access.category, tone: "warn" };
}

/** An issue source's name in the viewer's language: the core labels the local source in English. */
export function issueSourceName(source: Pick<TaskSource, "kind" | "label">, t: Translate): string {
  return source.kind === "local" ? t("issueSettings.local") : source.label;
}

/**
 * A local project's issue source choices and the one in force. Auto names
 * the source it resolves to only where the core's answer shows it: the
 * project reads its default now, or it is a folder, which is always Local.
 * GitHub is offered only to a Git project, and a stored choice the project
 * cannot take (GitHub for a folder) reads as Auto, the source the core falls
 * back to.
 */
export function issueSourceChoices(
  workspace: Workspace,
  stored: string | undefined,
  t: Translate,
): { value: IssueSourceChoice; options: { id: IssueSourceChoice; label: string }[] } {
  const source = workspace.tasks?.source ?? null;
  const resolved = source && (!source.chosen || !workspace.is_git) ? issueSourceName(source, t) : null;
  const repository = source?.kind === "github" ? source.name : (workspace.home_issues?.repository ?? null);
  const options: { id: IssueSourceChoice; label: string }[] = [
    { id: "auto", label: resolved ? t("issueSettings.autoResolved", { source: resolved }) : t("issueSettings.auto") },
    // GitHub's issues are offered only where the project's host reads them.
    ...(workspace.is_git && offers(projectHost(workspace), "issues") ? [{ id: "github" as const, label: repository ? t("issueSettings.githubRepository", { repository }) : "GitHub" }] : []),
    { id: "local", label: t("issueSettings.local") },
  ];
  return { value: options.find((option) => option.id === stored)?.id ?? "auto", options };
}

/** The interface font sizes Appearance offers, the native Settings range. */
export const FONT_SIZE_MIN = 11;
export const FONT_SIZE_MAX = 17;
/** The size every interface text token is drawn at when the setting is untouched. */
export const FONT_SIZE_BASE = 13;

/**
 * The accent choices, the native sheet's four, named by the token each one's
 * value and swatch come from; the class is spelled out for Tailwind's scanner.
 */
export const ACCENT_CHOICES: readonly { id: AccentName; token: string; swatch: string }[] = [
  { id: "lime", token: "--accent-choice-lime", swatch: "bg-accent-choice-lime" },
  { id: "sky", token: "--accent-choice-sky", swatch: "bg-accent-choice-sky" },
  { id: "violet", token: "--accent-choice-violet", swatch: "bg-accent-choice-violet" },
  { id: "amber", token: "--accent-choice-amber", swatch: "bg-accent-choice-amber" },
];

const HEX_COLOR = /^#[0-9a-f]{6}$/i;

/** The stored accent when it is one the page can draw; anything else leaves the token default. */
export function usableAccent(value: unknown): string | null {
  return typeof value === "string" && HEX_COLOR.test(value) ? value.toLowerCase() : null;
}

/** The stored interface size when it is inside the offered range; anything else leaves the base. */
export function usableFontSize(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) && value >= FONT_SIZE_MIN && value <= FONT_SIZE_MAX ? value : null;
}

/** The terminal font sizes Appearance offers, in pixels; the core refuses anything else. */
export const TERMINAL_FONT_SIZE_MIN = 10;
export const TERMINAL_FONT_SIZE_MAX = 24;
/** The size a terminal is drawn at when the setting is untouched, the `--text-terminal-base` token. */
export const TERMINAL_FONT_SIZE_BASE = 14;

/** The stored terminal size when it is inside the offered range; anything else leaves the token's size. */
export function usableTerminalFontSize(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) && value >= TERMINAL_FONT_SIZE_MIN && value <= TERMINAL_FONT_SIZE_MAX ? value : null;
}

/** The longest Terminal font name the core keeps, in characters (`TERMINAL_FONT_FAMILY_MAX_CHARS`). */
export const TERMINAL_FONT_FAMILY_MAX_CHARS = 128;

/** The stored Terminal font name, empty for the default; anything the core could not have kept reads as the default. */
export function usableTerminalFontFamily(value: unknown): string {
  return typeof value === "string" && value.trim() === value && [...value].length <= TERMINAL_FONT_FAMILY_MAX_CHARS && !/\p{Cc}/u.test(value) ? value : "";
}

const isReported = (value: string | number | null | undefined): value is string | number => value !== null && value !== undefined && value !== "";

/** A value the daemon or core did not report reads as unavailable, never as a guess; the copied diagnostics keep that word as data. */
export function shown(value: string | number | null | undefined): string {
  return isReported(value) ? String(value) : "unavailable";
}

/** `shown` for the sheet, where the missing word follows the interface language. */
export function shownIn(value: string | number | null | undefined, t: Translate): string {
  return isReported(value) ? String(value) : t("settings.unavailable");
}

/** An environment check's tone: `invalid` always needs attention, `absent` only when required. */
export function environmentTone(state: string, required: boolean): "ok" | "warn" | "muted" {
  if (state === "invalid") return "warn";
  if (state === "absent") return required ? "warn" : "muted";
  return "ok";
}

/** One line for the terminal engine's connection, from the core's own state words. */
export function engineLine(engine: EngineStatus | undefined, t: Translate): { text: string; tone: "ok" | "warn" | "error" } {
  const state = engine?.state;
  if (!state) return { text: t("settings.unavailable"), tone: "warn" };
  if (state === "connected") return { text: t("common.connected"), tone: "ok" };
  return { text: engineStateText(state, t), tone: "warn" };
}

/**
 * What a device row says. The core names `ready`, `unavailable` and
 * `disabled`; the remote status beside it adds whether an attempt is still
 * pending, so "never tried", "trying" and "failed" read differently.
 */
export function deviceState(device: Device, remote: RemoteStatus | undefined): { state: "local" | "ready" | "disabled" | "connecting" | "unavailable"; tone: "ok" | "warn" | "pending" | "local" } {
  if (device.kind !== "remote") return { state: "local", tone: "local" };
  if (device.state === "ready") return { state: "ready", tone: "ok" };
  if (device.state === "disabled") return { state: "disabled", tone: "warn" };
  // An attempt that stopped on a reason is not connected, whatever the
  // link's own status still says: one state at a time.
  if (device.problem != null && device.sign_in == null) return { state: "unavailable", tone: "warn" };
  // A link not connected is waited on only while an attempt runs: the
  // helper's link is being made, or it is made and the session has not
  // answered. One whose attempt ended is not connected, with Retry, as the
  // core answers `hide device list` (`device_command::connection`); a core
  // that says nothing of the helper is read as before.
  const host = device.host?.state;
  const waiting = remote?.state === "not_connected" || remote?.state === "connecting";
  if (host === "connecting" || (waiting && (host === "ready" || host === undefined))) return { state: "connecting", tone: "pending" };
  return { state: "unavailable", tone: "warn" };
}

export function deviceLine(device: Device, remote: RemoteStatus | undefined, t: Translate): { text: string; tone: "ok" | "warn" | "pending" | "local" } {
  const { state, tone } = deviceState(device, remote);
  return { text: t(`devices.line.${state}`), tone };
}

/**
 * Why a device's ssh did not connect, as one of three states by what the
 * operator does: sign in (needed or refused, the row's button reads Sign in),
 * check the changed server key with the `ssh <alias>` a terminal runs, or
 * retry a connection that could not be made. A retry shows ssh's last line,
 * which the row draws under this headline, or, where ssh has nothing useful
 * to say (no ssh, an old OpenSSH, a system Hide does not run on), the plain
 * sentence in `note`. ssh's other words are the diagnostic log's.
 * `platform` is the core machine's, where ssh runs, for how to install it.
 */
export function deviceProblemLine(problem: DeviceProblem | null | undefined, alias: string | null, t: Translate, platform?: string | null): { headline: string; note: string | null; command: string | null } | null {
  switch (problem) {
    case "sign_in_needed":
      return { headline: t("devices.problem.signInNeeded"), note: null, command: null };
    case "sign_in_refused":
      return { headline: t("devices.problem.signInRefused"), note: null, command: null };
    case "host_key_changed":
      return { headline: t("devices.problem.hostKeyChanged"), note: null, command: alias ? `ssh ${alias}` : null };
    case "cannot_connect":
      return { headline: t("devices.problem.cannotConnect"), note: null, command: null };
    case "ssh_missing": {
      const system = platform?.split(" ")[0];
      const note = system === "windows" ? "devices.problem.sshMissingWindows" : system === "linux" ? "devices.problem.sshMissingLinux" : "devices.problem.sshMissingOther";
      return { headline: t("devices.problem.cannotConnect"), note: t(note), command: null };
    }
    case "openssh_old":
      return { headline: t("devices.problem.cannotConnect"), note: t("devices.problem.opensshOld"), command: null };
    case "unsupported":
      return { headline: t("devices.problem.cannotConnect"), note: t("devices.problem.unsupported"), command: null };
    case "hide_updated":
      return { headline: t("devices.problem.cannotConnect"), note: t("devices.problem.hideUpdated"), command: null };
    case "windows_not_started":
      return { headline: t("devices.problem.cannotConnect"), note: t("devices.problem.windowsNotStarted"), command: null };
    default:
      return null;
  }
}

/**
 * Why a device this core dials is not connected, in one plain line for its
 * row (operator review 2026-11-23): what stopped its last attempt, else
 * what its helper says, on a connected device too; nothing while it is
 * still connecting or has nothing to say.
 * ssh's last line, the helper's own message and a test's stages are
 * Connection details', not the row's.
 */
export function deviceReason(device: Device, remote: RemoteStatus | undefined, t: Translate, platform?: string | null): string | null {
  if (device.kind !== "remote" || device.dials_in === true || device.sign_in != null) return null;
  const { state } = deviceState(device, remote);
  const problem = state === "unavailable" || state === "disabled" ? deviceProblemLine(device.problem, device.ssh_alias, t, platform) : null;
  if (problem) return problem.note ?? problem.headline;
  // The helper's failure is said on a connected device too: its Retry helper is on the row.
  const host = device.host;
  if (state !== "connecting" && host && host.consent !== "this_machine" && (host.state === "unavailable" || host.state === "unsupported" || host.state === "identity_changed" || host.state === "not_allowed")) return hostLine(host, t).text;
  return null;
}

/**
 * Whether trying the connection again from this Hide can help: a changed
 * server key is checked in a terminal, and a Hide an update replaced
 * connects only once it is opened again.
 */
export function retryCanHelp(problem: DeviceProblem | null | undefined): boolean {
  return problem !== "host_key_changed" && problem !== "hide_updated";
}

/** Whether the row's Retry starts a sign-in, which it then reads as (B8, B14). */
export function retrySignsIn(problem: DeviceProblem | null | undefined): boolean {
  return problem === "sign_in_needed" || problem === "sign_in_refused";
}

/**
 * Whether the device waits on the operator's sign-in (B15): a question or a
 * browser page its row asks about now, or an attempt that stopped because
 * nobody could be asked.
 */
export function deviceWaitsForSignIn(device: Pick<Device, "sign_in" | "problem">): boolean {
  return device.sign_in != null || device.problem === "sign_in_needed";
}

/**
 * What a screen showing a device's last state says while the device is away:
 * the machine's name and that it is not connected, and for a failed sign-in
 * or connection its state, with the terminal command or Hide's sentence in
 * the hint. A device that waits on a sign-in says so and leads to its row in
 * Settings, where it is answered
 * (B15). The words the connection failed with are the device row's and the
 * diagnostic log's, never this sentence.
 */
export function deviceAwayLine(device: Device, name: string, t: Translate): { text: string; hint: string | null; toRow: boolean } {
  if (deviceWaitsForSignIn(device)) {
    return { text: t("panes.workspace.staleProblem", { device: name, problem: t("devices.signIn.waiting") }), hint: t("devices.signIn.answerOnRow"), toRow: true };
  }
  const problem = deviceProblemLine(device.problem, device.ssh_alias, t);
  if (!problem) return { text: t("panes.workspace.stale", { device: name }), hint: null, toRow: false };
  const hint = problem.command ? `${t("devices.problem.checkInTerminal")}: ${problem.command}` : problem.note;
  return { text: t("panes.workspace.staleProblem", { device: name, problem: problem.headline }), hint, toRow: false };
}

/** The helper line a device row carries: whether file and Git work may run there, and why not. */
export function hostLine(host: DeviceHost | undefined, t: Translate): { text: string; tone: "ok" | "warn" | "pending" | "muted" | "local" } {
  if (!host || host.consent === "this_machine") return { text: t("devices.helper.local"), tone: "local" };
  switch (host.state) {
    case "ready":
      return { text: host.platform ? t("devices.helper.readyPlatform", { platform: host.platform }) : t("devices.helper.ready"), tone: "ok" };
    case "connecting":
      return { text: t("devices.helper.connecting"), tone: "pending" };
    case "not_allowed":
      return { text: host.consent === "outdated" ? t("devices.helper.consentOutdated") : t("devices.helper.notAllowed"), tone: "muted" };
    case "identity_changed":
      return { text: t("devices.helper.identityChanged"), tone: "warn" };
    case "unsupported":
      return { text: t("devices.helper.unsupported"), tone: "warn" };
    default:
      return { text: t("devices.helper.unavailable"), tone: "warn" };
  }
}

/**
 * What the operator agrees to when a device is added or allowed (PRD
 * device-parity D-12, B12): every part of Hide's kit and where it goes, what
 * keeps running, and what is never touched. The same words back the add form
 * and the row's Allow; they are said once, and nothing asks per part.
 */
export function kitConsentTerms(helperRoot: string | null, cliDir: string | null, t: Translate): string[] {
  return [
    t("devices.terms.copy", { root: helperRoot ?? t("devices.helperFolder") }),
    t("devices.terms.configure", { cliDir: cliDir ?? t("devices.commandFolder") }),
    t("devices.terms.runtime"),
    t("devices.terms.confirm"),
    t("devices.terms.remove"),
  ];
}

/**
 * What removing a device does to Hide's kit on it, in one line (PRD
 * device-parity B22): with its helper connected the parts come off and records
 * stay; without one nothing on the device changes.
 */
export function kitRemovalLine(device: Device, t: Translate): string {
  const where = device.ssh_alias ?? registeredName(device);
  const sharing = device.kit?.shares_account_with;
  if (sharing) {
    return t("devices.removal.shared", { other: sharing, alias: where });
  }
  if (device.host?.state === "ready") {
    const folder = device.host?.helper_root ? ` (${device.host.helper_root})` : "";
    return t("devices.removal.connected", { alias: where, folder });
  }
  return t("devices.removal.disconnected", { alias: where });
}

/** A kit part's state as the machine rows word it (PRD device-parity B7). */
export function kitPartLine(part: Pick<KitComponent, "state">, t: Translate): { text: string; tone: "ok" | "warn" | "error" | "muted" } {
  switch (part.state) {
    case "installed":
      return { text: t("settings.kit.installed"), tone: "ok" };
    case "outdated":
      return { text: t("settings.kit.outdated"), tone: "warn" };
    case "not_installed":
      return { text: t("settings.kit.notInstalled"), tone: "warn" };
    case "removed":
      return { text: t("settings.kit.removed"), tone: "warn" };
    case "failed":
      return { text: t("settings.kit.failed"), tone: "error" };
    case "absent":
      return { text: t("settings.kit.absent"), tone: "muted" };
    case "off":
      return { text: t("common.off"), tone: "muted" };
  }
}

/**
 * A part as the details list words it: its state, and why when the reason says
 * something the state does not. A part that is not on the machine because its
 * agent is not there says so once ("Not on this machine"), never again as a
 * reason that repeats it.
 */
export function kitPartText(part: Pick<KitComponent, "state" | "why">, t: Translate): string {
  const line = kitPartLine(part, t);
  const why = part.state !== "absent" && part.state !== "installed" ? kitWhyText(part.why, t) : null;
  return why ? `${line.text}: ${why}` : line.text;
}

/**
 * What the core says Reinstall repairs on a machine (B54), the only things a
 * device row mentions; none for a machine whose kit does not run.
 */
export function kitProblems(kit: Device["kit"]): KitProblem[] {
  if (!kit || kit.unavailable) return [];
  return kit.problems;
}

/**
 * The one line a machine says when its kit pass stopped before changing
 * anything: what stopped it, the folder or file at fault, and what the
 * operator changes, naming the variable that chose Hide's state folder when
 * one did.
 */
export function kitRefusalLine(refusal: KitRefusal, t: Translate): string {
  const path = refusal.path ?? "";
  switch (refusal.cause) {
    case "unsafe":
      if (!refusal.variable) return t("devices.kitRefused.unsafe", { path });
      // The background service outlives the app and reads the variable only when it starts, so this machine's line names how to stop it.
      return refusal.stop
        ? t("devices.kitRefused.unsafeVariableStop", { variable: refusal.variable, path, stop: refusal.stop })
        : t("devices.kitRefused.unsafeVariable", { variable: refusal.variable, path });
    case "record":
      return t("devices.kitRefused.record", { path });
    case "projects":
      return t("devices.kitRefused.projects");
    case "busy":
      return t("devices.kitRefused.busy");
    default:
      // A cause a newer machine named that this build does not know.
      return t("devices.kitRefused.other");
  }
}

/**
 * Whether Retry is offered: a registered SSH device that is not connected and
 * not mid-attempt, which one waiting on a sign-in is. A changed server key has
 * the terminal check as its one action: a retry before it is refused again.
 */
export function canRetryDevice(device: Device, remote: RemoteStatus | undefined): boolean {
  return device.kind === "remote" && device.state !== "ready" && device.sign_in == null && retryCanHelp(device.problem) && deviceState(device, remote).tone !== "pending" && !helperRetries(device);
}

/**
 * Whether the row's one retry is its helper's (`Retry helper`): a helper
 * that failed under granted consent, with no ssh problem or sign-in, is
 * started again by itself, and the device's Retry does not stand beside it.
 */
export function helperRetries(device: Device): boolean {
  const host = device.host;
  return device.kind === "remote" && device.dials_in !== true && host?.state === "unavailable" && host.consent === "granted" && device.problem == null && device.sign_in == null;
}

/**
 * What removing a device takes from Hide: its registered projects and its
 * open file tabs; and the drafts it leaves, which stay in this browser to
 * export or discard (PRD S5.5 B26). Nothing on the device is counted, because
 * nothing there is touched.
 */
export function deviceRemovalLines(
  deviceId: string,
  registrations: readonly { device_id: string }[],
  tabs: readonly { id: string; device_id: string; dirty: boolean }[],
  drafts: readonly { device: string | null }[],
  /** Tabs whose draft is not stored here and leaves only as the file the operator exported (B44). */
  onlyExported: (tabId: string) => boolean,
  t: Translate,
): string[] {
  const projects = registrations.filter((row) => row.device_id === deviceId).length;
  const own = tabs.filter((tab) => tab.device_id === deviceId);
  const exportedOnly = own.filter((tab) => tab.dirty && onlyExported(tab.id)).length;
  const unsaved = own.filter((tab) => tab.dirty).length - exportedOnly + drafts.filter((draft) => draft.device === deviceId).length;
  const lines: string[] = [];
  if (projects > 0 || own.length > 0) {
    lines.push(t("devices.removal.effects", { projects: t("devices.removal.projects", { count: projects }), tabs: t("devices.removal.tabs", { count: own.length }) }));
  }
  if (unsaved > 0) lines.push(t("devices.removal.drafts", { count: unsaved }));
  if (exportedOnly > 0) lines.push(t("devices.removal.exported", { count: exportedOnly }));
  return lines;
}

/**
 * The device's open tabs whose draft lives only in the tab because storing it
 * failed (B44). Removing the device closes its tabs, which would lose those
 * drafts, so the removal waits until each is exported or saved (B26): a tab
 * whose current draft is the text last exported is no longer held.
 */
export function unstoredDeviceDrafts(
  deviceId: string,
  tabs: readonly { id: string; device_id: string; path: string }[],
  unstored: ReadonlySet<string>,
  exported: (tabId: string) => boolean = () => false,
): string[] {
  return tabs.filter((tab) => tab.device_id === deviceId && unstored.has(tab.id) && !exported(tab.id)).map((tab) => tab.path);
}

/**
 * Whether the tab's current draft is exactly the text the operator last
 * exported. A tab with no draft edited in this page exported the document it
 * holds, which only an edit (a draft) can change.
 */
export function draftExported(exported: ReadonlyMap<string, string>, current: (tabId: string) => string | null) {
  return (tabId: string) => {
    const text = exported.get(tabId);
    return text !== undefined && (current(tabId) ?? text) === text;
  };
}

export type DiagnosticsInput = {
  daemon: DaemonInfo | null;
  connection: string;
  engine: EngineStatus | undefined;
  environment: EnvironmentStatus[];
  diagnostics: CoreDiagnostic[];
  lastError: { kind: string; message: string } | null | undefined;
  userAgent: string;
};

/**
 * Copy diagnostics' input from what the stores hold, the same for Settings'
 * About and the sidebar's Help menu (PRD sidebar-titlebar-refresh D-12).
 */
export function diagnosticsInputOf(state: { daemon: DaemonInfo | null; connection: string; rest: { status?: { engine?: EngineStatus; environment?: EnvironmentStatus[]; diagnostics?: CoreDiagnostic[]; last_error?: { kind: string; message: string } | null } } | null }, userAgent: string): DiagnosticsInput {
  const status = state.rest?.status;
  return {
    daemon: state.daemon,
    connection: state.connection,
    engine: status?.engine,
    environment: status?.environment ?? [],
    diagnostics: status?.diagnostics ?? [],
    lastError: status?.last_error,
    userAgent,
  };
}

/** How many of the core's newest diagnostics the copy carries. */
export const COPIED_DIAGNOSTICS = 40;

/**
 * The text Copy diagnostics puts on the clipboard: daemon identity, engine
 * state, environment checks and the core's own recent diagnostics. It never
 * carries the page token, terminal output or anything the operator typed into
 * a pane: none of those are inputs here, and every line is redacted anyway.
 */
export function diagnosticsText(input: DiagnosticsInput): string {
  const lines: string[] = ["Hide web shell diagnostics"];
  const daemon = input.daemon;
  lines.push(`daemon: ${daemon ? `hided ${daemon.version} pid ${daemon.pid} schema ${daemon.schema_version}` : "unavailable"}`);
  lines.push(`state: ${shown(daemon?.core_state_path)}`);
  lines.push(`engine: ${shown(input.engine?.state)}`);
  lines.push(`connection: ${input.connection}`);
  lines.push(`browser: ${input.userAgent}`);
  for (const row of input.environment) lines.push(`env ${row.key}: ${row.state}${row.message ? ` - ${row.message}` : ""}`);
  if (input.lastError) lines.push(`last error: ${input.lastError.kind}: ${input.lastError.message}`);
  for (const row of input.diagnostics.slice(-COPIED_DIAGNOSTICS)) {
    lines.push(`${new Date(row.occurred_at).toISOString()} ${row.kind}: ${row.message}`);
  }
  return redact(lines.join("\n"));
}
