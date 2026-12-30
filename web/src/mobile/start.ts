// The phone's start sheet (PRD home-device-rail D-24, B42-B46): what it
// preselects from the catalog hided sends, why a start cannot leave yet, and
// the words for each refusal, named by catalog key. Pure, so every rule is
// tested without a socket.

import { inputFailure, type Notice, type PhoneUsage, type StartCatalog, type StartKind, type StartKindEntry, type StartTarget } from "./protocol";
import { PROVIDER_KINDS, catalogFor, effortToSend, effortsFor, providerLabel, startKinds, takesModel, type ModelCatalog } from "../agentPicker";
import { agentAdapter, builtinAgentAdapter, startedCopies } from "../agentAdapters";
import { accountLeft, weeklyLeft } from "../agentProfiles";

/** The longest instruction hided starts an agent with (hided/src/mobile/start.rs MAX_PROMPT_CHARS). */
export const MAX_START_CHARS = 4000;

/** The agents the sheet offers for `target`: every kind Hide starts, a copy only on a machine that has it, which names it beside its profiles. */
export function startChoices(target: StartTarget | null): readonly { id: StartKind; label: string }[] {
  return startKinds()
    .filter((id) => builtinAgentAdapter(id) || target?.profiles?.[id] !== undefined)
    .map((id) => ({ id, label: providerLabel(id) }));
}

/** What the operator changed in the sheet; anything not changed follows the remembered choice. */
export type StartChoice = { target: string | null; kind: StartKind | null; /** "" is the agent's own default. */ model: string | undefined; effort: string | undefined };

export const NO_CHOICE: StartChoice = { target: null, kind: null, model: undefined, effort: undefined };

export type StartSelection = {
  target: StartTarget | null;
  /** The project `target` belongs to, whose checkouts the branch list offers. */
  project: StartProject | null;
  kind: StartKind;
  /** The catalog id sent, or null for the CLI's own default. */
  model: string | null;
  /** The effort sent, or null for the CLI's own default. */
  effort: string | null;
  /** The efforts offered; none where the agent takes none, its model takes none, or the computer takes none from a phone. */
  efforts: readonly string[];
  /** The model list of `kind` where the start would run; null for a kind whose start takes no model. */
  catalog: ModelCatalog | null;
};

/** Why an instruction cannot be sent yet, checked before it leaves the phone; `files` alone are one, as they are a reply. */
export function startProblem(text: string, files = 0): "empty" | "too_long" | "control_characters" | null {
  if (text.trim().length === 0 && files === 0) return "empty";
  if ([...text].length > MAX_START_CHARS) return "too_long";
  // eslint-disable-next-line no-control-regex
  if (/[\u0000-\u0008\u000b-\u001f\u007f-\u009f]/.test(text)) return "control_characters";
  return null;
}

/** One project of the sheet's project list: its checkouts, the main one first, then the rest as the catalog lists them. */
export type StartProject = { key: string; label: string; targets: StartTarget[] };

/** One device's projects in the project list; `label` null is the core's own machine, which the phone names from `core_platform`. */
export type StartDevice = { deviceId: string; label: string | null; connected: boolean; projects: StartProject[] };

/**
 * The project list (docs/UI_BEHAVIOR.md, The phone app): the targets gathered
 * into each device's projects, in the order the catalog lists them, which is
 * the core's own machine first. A Mac that predates `project` names none, so
 * each of its targets is a project of its own, named by its place.
 */
export function startDevices(catalog: StartCatalog | null): StartDevice[] {
  const devices: StartDevice[] = [];
  const projects = new Map<string, StartProject>();
  for (const target of catalog?.targets ?? []) {
    let device = devices.find((candidate) => candidate.deviceId === target.device_id);
    if (!device) {
      device = { deviceId: target.device_id, label: target.device_label, connected: target.connected, projects: [] };
      devices.push(device);
    }
    const key = `${target.device_id}\u0000${target.project_id ?? target.id}`;
    let project = projects.get(key);
    if (!project) {
      project = { key, label: target.project ?? target.place, targets: [] };
      projects.set(key, project);
      device.projects.push(project);
    }
    if (target.main) project.targets.unshift(target);
    else project.targets.push(target);
  }
  return devices;
}

/** What the sheet shows selected: the first project's main checkout until the operator picks (none when no device has a project), the remembered kind and model until then. */
export function selectionOf(catalog: StartCatalog | null, choice: StartChoice): StartSelection {
  const projects = startDevices(catalog).flatMap((device) => device.projects);
  const project = projects.find((candidate) => candidate.targets.some((target) => target.id === choice.target)) ?? projects[0] ?? null;
  const target = project?.targets.find((candidate) => candidate.id === choice.target) ?? project?.targets[0] ?? null;
  const chosen = choice.kind ?? catalog?.remembered.kind ?? PROVIDER_KINDS[0];
  // A remembered copy the target's machine does not have falls back to the first agent, as the desktop's panel does.
  const kind = chosen && target && startedCopies().includes(chosen) && !startChoices(target).some((row) => row.id === chosen) ? PROVIDER_KINDS[0] : chosen;
  if (!kind) throw new Error("No start adapter declared");
  const entry = catalog?.kinds.find((candidate) => candidate.id === kind) ?? null;
  const list = takesModel(kind) ? listOf(catalog, entry, target, kind) : null;
  // A remembered model the catalog does not list is still the one sent: the CLI decides, never a quiet swap (B32).
  // A kind whose start takes no model sends none, as the desktop's panel does.
  const model = list ? (choice.model ?? catalog?.remembered.models[kind]) || null : null;
  const wanted = (choice.effort ?? catalog?.remembered.efforts?.[kind]) || null;
  const efforts = effortsFor({ kind, model }, list).filter((effort) => entry?.efforts?.includes(effort));
  const effort = effortToSend({ kind, model, effort: wanted }, list);
  return { target, project, kind, model, effort: effort !== null && efforts.includes(effort) ? effort : null, efforts, catalog: list };
}

/** No machine's id, whose lists nobody sends. */
const NOWHERE = "";

/**
 * The model list a start of `kind` in `target` is chosen from, by the desktop's own rule (`catalogFor`): the machine's, in the profile
 * the start runs with, and with no target the computer's own models by name alone, since where it would run is not known. An older
 * computer sends its models' ids alone; one with none to list leaves the default.
 */
function listOf(catalog: StartCatalog | null, entry: StartKindEntry | null, target: StartTarget | null, kind: StartKind): ModelCatalog {
  if (!catalog?.agents) return entry && entry.models.length > 0 ? { state: "ready", models: entry.models } : { state: "unavailable", reason: null };
  // The computer sends each profile's list as read at its version now, by its name.
  const providers = catalog.agents.map((row) => ({ ...row, profile_models: row.profile_models.map((read) => ({ ...read, version: 0 })) }));
  const profile = target?.profiles?.[kind];
  return catalogFor({ providers }, kind, profile ? { id: profile, version: 0 } : null, target ? (target.device_label === null ? null : target.device_id) : NOWHERE, null);
}

/** The selection of a hand-over of a pull request in `project`: where its start would run, whose accounts and lists its choices are; a project the catalog left out has none, and no other project's stand in for it. */
export function delegateSelection(catalog: StartCatalog | null, choice: StartChoice, project: string): StartSelection {
  return selectionOf(catalog && { ...catalog, targets: catalog.targets.filter((target) => target.project_id === project) }, choice);
}

/** An agent of the sheet's list as a start in the chosen place runs it: the profile it runs with, null for the agent's default account, and that account's weekly percent left, null where it is not known. */
export type StartAccount = { profile: string | null; left: number | null };

/**
 * The account a start of `kind` in `target` runs in, with its weekly percent left as the desktop's start menu says it
 * (`startItems`); null, which draws the agent alone, while the machine lists no profile. The usage is the open computer's
 * own, so another device's accounts have no percent.
 */
export function startAccount(target: StartTarget | null, kind: StartKind, usage: PhoneUsage | null, now: number): StartAccount | null {
  if (!target?.profiles) return null;
  // A copy's one profile is the copy itself, whose account the usage does not read.
  if (!builtinAgentAdapter(kind)) return { profile: null, left: null };
  const profile = target.profiles[kind] ?? null;
  const agent = agentAdapter(kind)?.agent_cli ?? kind;
  const row = target.device_label === null ? usage?.agents.find((one) => one.agent === agent) : undefined;
  const left = !row ? null : profile === null ? weeklyLeft(row.limits, now) : accountLeft(row.limits, row.profiles?.find((one) => one.label === profile), now);
  return { profile, left };
}

/**
 * Whether a start that did not answer ok may still have started its agent:
 * then a resend keeps its request id and hided answers it once (B43). Any
 * other answer is final, and tapping Start again is a new start with a new id.
 */
export function mayHaveStarted(reason: string | null): boolean {
  return reason === "timeout" || reason === "in_flight" || reason === "offline";
}

/** The line inside the sheet for a refused or failed start. */
export function startFailure(reason: string | null): Notice {
  switch (reason) {
    case "in_flight":
      return { key: "mobile.start.inFlight" };
    case "timeout":
      return { key: "mobile.start.timeout" };
    case "offline":
      return { key: "mobile.start.offline" };
    case "empty":
      return { key: "mobile.start.empty" };
    case "too_long":
      return { key: "mobile.start.tooLong", limit: MAX_START_CHARS };
    case "control_characters":
    case "agent_start.invalid_prompt":
      return { key: "mobile.start.controlCharacters" };
    case "unknown_target":
    case "overview.unknown_checkout":
      return { key: "mobile.start.unknownTarget" };
    case "unknown_kind":
    case "agent_start.unknown_provider":
      return { key: "mobile.start.unknownKind" };
    case "unknown_model":
    case "agent_start.unknown_model":
      return { key: "mobile.start.unknownModel" };
    case "agent_start.model_characters":
      return { key: "mobile.start.modelCharacters" };
    case "agent_start.model_too_long":
      return { key: "mobile.start.modelTooLong" };
    case "unknown_effort":
    case "agent_start.unknown_effort":
      return { key: "mobile.start.unknownEffort" };
    case "task_operation.busy":
      return { key: "mobile.start.busy" };
    case "revoked":
    case "mobile_off":
      return { key: "mobile.start.revoked" };
    case "unavailable":
      return { key: "mobile.start.unavailable" };
    case "agent_failed":
      return { key: "mobile.start.agentFailed" };
    // The files' own refusals are a reply's.
    case "attachment_lost":
    case "attachment_failed":
    case "device_unreachable":
      return inputFailure(reason);
    default:
      return { key: "mobile.start.failed" };
  }
}
