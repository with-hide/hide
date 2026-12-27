// The kind, model and effort every start surface chooses (PRD home-device-rail
// D-18, D-20), on the desktop and the phone: the remembered choice the core
// keeps (`ui_state.agent_start`), the model list the provider catalog answers,
// and the one observation the catalog needs while any picker shows. Pure, so the rules read and test on
// their own; `components/agent-picker.tsx` draws them.

import type { AgentStartChoice, AiProfileModels, AiProvider } from "./snapshot";
import { AGENT_ADAPTERS, agentAdapter, agentProductName, startAdapter, startedCopies, startKind } from "./agentAdapters";

/** The kinds hide starts with a model choice; `terminal` is a tab alone and has no model. */
export type ProviderKind = NonNullable<AgentStartChoice["kind"]>;
export const PROVIDER_KINDS: readonly ProviderKind[] = AGENT_ADAPTERS
  .filter((row) => row.can_start)
  .map((row) => row.agent_cli as ProviderKind);

/** Every kind Hide starts: the built-in ones, then the operator's copies with a folder of their own, each under its own id. */
export function startKinds(): readonly ProviderKind[] {
  return [...PROVIDER_KINDS, ...startedCopies()];
}

/**
 * The picker's short label of a kind Hide starts (`Claude`). A kind with no start adapter (an agent a definition file adds to Hide
 * Bot's, one a later computer names) is named as any agent without one is, by its product's name or the kind as written.
 */
export function providerLabel(kind: string): string {
  return AGENT_ADAPTERS.find((row) => row.can_start && row.agent_cli === kind)?.picker_label ?? agentProductName(kind);
}

export type AgentKind = ProviderKind | "terminal";

/** One picker's value: the kind, the catalog id of its model and its reasoning effort, each null for the CLI's own default. */
export type AgentSelection = { kind: AgentKind; model: string | null; effort: string | null };

const NOTHING_REMEMBERED: AgentStartChoice = { kind: null, models: {} };

/** The kind a picker opens on: the last one a start named, Claude before any. */
export function rememberedSelection(start: AgentStartChoice | undefined): AgentSelection {
  const remembered = start ?? NOTHING_REMEMBERED;
  const kind = remembered.kind && startKinds().includes(remembered.kind) ? remembered.kind : PROVIDER_KINDS[0];
  if (!kind) throw new Error("No start adapter declared");
  return selectKind(kind, remembered);
}

/** The selection after the kind menu changes: that kind's remembered model and effort, never the other kind's. */
export function selectKind(kind: AgentKind, start: AgentStartChoice | undefined): AgentSelection {
  if (kind === "terminal") return { kind, model: null, effort: null };
  const remembered = start ?? NOTHING_REMEMBERED;
  return { kind, model: remembered.models[kind] ?? null, effort: remembered.efforts?.[kind] ?? null };
}

/**
 * The model list of one agent item: the catalog's `ready` list, the last one
 * seen while the catalog is read again, or the reason there is none (null
 * when the provider answered with an empty list). `loading` is every state
 * where the catalog has not answered yet. A ready list carries the names the
 * agent shows for its models where they differ (`labels`: a start passes the
 * model, a menu shows its label), what its CLI says of a start that names no
 * model or effort (`runsDefault`, the listed model it runs, and each model's
 * `efforts`), and `fromDefault` when a profile's own list could not be read
 * and the agent's is offered in its place, which says neither.
 */
export type ModelCatalog =
  | ({ state: "ready"; fromDefault?: true } & Listed)
  | { state: "loading" }
  | { state: "unavailable"; reason: string | null };

type Listed = { models: readonly string[]; labels?: Readonly<Record<string, string>>; runs?: Readonly<Record<string, string>>; runsDefault?: string; efforts?: AiProvider["model_efforts"] };

type ListFields = "models" | "model_labels" | "model_runs" | "cli_default_model" | "model_efforts";

/** What a model menu reads of an agent's row: the snapshot's `background_ai.providers`, or the same rows as a computer sends its phone. */
export type AgentLists = Pick<AiProvider, "agent" | "state" | ListFields> &
  Partial<Pick<AiProvider, "device_id" | "models_unavailable_reason" | "message">> & { profile_models?: readonly Pick<AiProfileModels, "profile" | "version" | ListFields>[] };

/**
 * The agents' own lists seen so far, kept for the page's life so a second open shows one at once; one per
 * agent kind. A profile's list is never kept here: the snapshot keeps its last read until the next lands, and
 * a list of a removed profile or of its version before an edit is not its list.
 */
const lastLists = new Map<ProviderKind, Listed>();

const ready = (listed: Listed): Extract<ModelCatalog, { state: "ready" }> => ({
  state: "ready",
  models: listed.models,
  ...(listed.labels && Object.keys(listed.labels).length > 0 ? { labels: listed.labels } : {}),
  ...(listed.runs && Object.keys(listed.runs).length > 0 ? { runs: listed.runs } : {}),
  ...(listed.runsDefault ? { runsDefault: listed.runsDefault } : {}),
  ...(listed.efforts && Object.keys(listed.efforts).length > 0 ? { efforts: listed.efforts } : {}),
});

const listedOf = (row: Pick<AiProvider, ListFields>): Listed => ({ models: row.models, labels: row.model_labels, runs: row.model_runs, runsDefault: row.cli_default_model, efforts: row.model_efforts });

/** Whether the core has not read this row's lists yet, which it does by itself, whatever the row says of the sign-in. */
export const listsUnread = (row: { state: string; models_unavailable_reason?: string | null }) => row.state === "unread" || row.models_unavailable_reason === "not_observed";

/** A list offered in another's place: its models by their names, with nothing of what a start that names none runs there. */
const unsaid = ({ models, labels, runs }: Listed) => ready({ models, labels, runs });

/** A profile of the chosen machine, as the start surfaces name it: its id and its version now. */
export type ProfileItem = { id: string; version: number };

/**
 * The model list of `kind`'s item `profile` (omitted or null is the agent's built-in default), as the core
 * read it in that profile's own environment (PRD agent-profiles-phase2 D-09, B9). A profile's list counts only
 * when it was read at the profile's version now: its list, or, when that read failed, the agent's own list
 * marked `fromDefault`. Before such a read it is loading while the agent's list is in, and otherwise fails
 * with the agent's. `device` is the connected device the agent runs on, null for the core's own machine: a
 * device's own list once it is read, and until then, or where Hide reads none (a paired computer), the core
 * machine's models alone, since what a start with none named runs is each machine's own. `kept` is where the
 * agent's last list is kept for a read in progress; a phone, which looks at one computer after another, keeps none.
 */
export function catalogFor(ai: { providers: readonly AgentLists[] } | undefined, kind: ProviderKind, profile?: ProfileItem | null, device: string | null = null, kept: Map<ProviderKind, Listed> | null = lastLists): ModelCatalog {
  // A start names the agent by its engine kind (`agy`); its Hide AI row is joined by the kit's adapter id (`antigravity`).
  // A copy's lists are its base's row's, read in the copy's own profile.
  const agent = startKind(kind) === kind ? startAdapter(kind)?.id : undefined;
  const provider = ai?.providers.find((row) => row.agent === agent && (row.device_id ?? null) === device);
  if (device !== null && !(provider && provider.models.length > 0)) {
    const own = catalogFor(ai, kind, null, null, kept);
    return own.state === "ready" ? unsaid(own) : own;
  }
  if (profile) return profileCatalog(provider, profile, catalogFor(ai, kind, null, device, kept));
  if (provider && provider.models.length > 0) {
    const listed = listedOf(provider);
    // Only the core machine's lists are kept: a device's row goes with it.
    if (device === null) kept?.set(kind, listed);
    return ready(listed);
  }
  const last = kept?.get(kind);
  if (last) return ready(last);
  if (!ai || (provider && listsUnread(provider))) return { state: "loading" };
  if (!provider) return { state: "unavailable", reason: null };
  return { state: "unavailable", reason: provider.models_unavailable_reason ?? provider.message ?? null };
}

/**
 * The list of `provider`'s profile `profile`, given the agent's own list on that row's machine: the profile's
 * list read at its version now, or, when that read failed, the agent's list marked `fromDefault`. Before such a
 * read it is loading, unless the agent itself cannot answer. The start surfaces ask it through `catalogFor`;
 * Settings › Hide AI asks it of the row of the machine an item runs on.
 */
export function profileCatalog(provider: Pick<AgentLists, "profile_models"> | undefined, profile: ProfileItem, agentList: ModelCatalog): ModelCatalog {
  const own = provider?.profile_models?.find((row) => row.profile === profile.id && row.version === profile.version);
  if (own && own.models.length > 0) return ready(listedOf(own));
  // Its read at this version failed: the agent's own list stands in, and the reason is in the log.
  if (own) return agentList.state === "ready" ? { ...unsaid(agentList), fromDefault: true } : agentList;
  // Not read at this version yet: the core reads every startable profile once by itself, unless the agent itself
  // cannot answer.
  return agentList.state === "unavailable" ? agentList : { state: "loading" };
}

/** The name a menu shows for `model`: the agent's own where it gave one, else the model itself. */
export function modelLabel(catalog: ModelCatalog | null, model: string): string {
  return (catalog?.state === "ready" && catalog.labels?.[model]) || model;
}

/** The listed model a start that names none runs, which a menu marks; null where the agent's CLI does not say. */
export function defaultModelId(catalog: ModelCatalog | null): string | null {
  return (catalog?.state === "ready" && catalog.runsDefault) || null;
}

/** That model by the name the menu shows. */
export function defaultModel(catalog: ModelCatalog | null): string | null {
  const id = defaultModelId(catalog);
  return id === null ? null : modelLabel(catalog, id);
}

/**
 * What a press on `id` chooses while `chosen` is (null for nothing chosen): the default goes back to nothing chosen, so
 * a checkout's own settings win again, and so does the chosen one where the CLI does not say its default, since no row
 * is marked to go back by.
 */
export function pickedChoice(id: string, chosen: string | null, byDefault: string | null): string | null {
  return id === byDefault || (byDefault === null && id === chosen) ? null : id;
}

/** What the CLI says of the efforts of the model a start of `model` runs, the default one where it names none. */
function effortsSaid(catalog: ModelCatalog | null, model: string | null) {
  if (catalog?.state !== "ready") return undefined;
  const runs = model ?? catalog.runsDefault;
  return runs === undefined ? undefined : catalog.efforts?.[runs];
}

/** The reasoning efforts an agent takes at its start, from its adapter; none for one Hide does not start with an effort, and for a terminal. */
export function effortsOf(agent: string): readonly string[] {
  return agentAdapter(agent)?.efforts ?? [];
}

/** `efforts` less the ones the CLI says `model`, or the default one where it is null, does not take; all of them where it does not say. */
export function effortsTaken(efforts: readonly string[], catalog: ModelCatalog | null, model: string | null): readonly string[] {
  const takes = effortsSaid(catalog, model)?.takes;
  return efforts.filter((effort) => takes?.includes(effort) ?? true);
}

/** The efforts a start of `selection` offers: its agent's, less the ones the CLI says its model does not take. */
export function effortsFor(selection: Pick<AgentSelection, "kind" | "model">, catalog: ModelCatalog | null): readonly string[] {
  return effortsTaken(effortsOf(selection.kind), catalog, modelToSend(selection));
}

/** The efforts a menu over a saved choice lists: `effortsFor`'s, and the saved one, so it shows even where its model does not take it. */
export function effortsWithSaved(selection: AgentSelection, catalog: ModelCatalog | null): readonly string[] {
  const offered = effortsFor(selection, catalog);
  return effortsOf(selection.kind).filter((effort) => effort === selection.effort || offered.includes(effort));
}

/** The effort a start that names none runs at with this model; null where the CLI does not say, never a guess. */
export function defaultEffort(selection: Pick<AgentSelection, "kind" | "model">, catalog: ModelCatalog | null): string | null {
  return effortsSaid(catalog, modelToSend(selection))?.default ?? null;
}

/** What a start names of its model and effort, each null for the CLI's own default. */
export type Launch = { model: string | null; effort: string | null };

/** What a start of `selection` sends, from the list its menus show: the one place every start surface takes it from. */
export function launchToSend(selection: AgentSelection, catalog: ModelCatalog | null): Launch {
  return { model: modelToSend(selection), effort: effortToSend(selection, catalog) };
}

/** Forgets the kept lists; tests start from a page that has seen none. */
export function forgetCatalogs() {
  lastLists.clear();
}

/** Whether a start of `kind` takes a model: its adapter declares one (`can_pick_model`); a terminal never does. */
export function takesModel(kind: AgentKind): boolean {
  return agentAdapter(kind)?.can_pick_model === true;
}

/**
 * The model a start sends: the selection's own, listed or not. The catalog is
 * this Mac's reading and the target may be another device, so hide never
 * swaps a model it does not list for another; the CLI decides, and its
 * refusal is what the pane then shows (PRD home-device-rail B32). A kind
 * whose start takes no model sends none, even one remembered for it before
 * the core refused it.
 */
export function modelToSend(selection: Pick<AgentSelection, "kind" | "model">): string | null {
  if (!takesModel(selection.kind)) return null;
  return selection.model;
}

/** The effort a start sends and its menu shows: the selection's own while its agent and model offer it, else the CLI's default. */
export function effortToSend(selection: AgentSelection, catalog: ModelCatalog | null): string | null {
  return selection.effort !== null && effortsFor(selection, catalog).includes(selection.effort) ? selection.effort : null;
}

/**
 * One observation of the catalog for every picker showing: the first opens
 * it, the last closes it, so two pickers do not switch each other off.
 */
export function createCatalogObserver(send: (observing: boolean) => void) {
  let holders = 0;
  return {
    acquire(): () => void {
      holders += 1;
      if (holders === 1) send(true);
      let released = false;
      return () => {
        if (released) return;
        released = true;
        holders -= 1;
        if (holders === 0) send(false);
      };
    },
    holders: () => holders,
  };
}
