// What a bar shows of the model and the effort a session runs with: one rule
// for a pane's session bar and a Hide Bot thread's box bar, on the desktop and
// on the phone. The core says where each value came from (`ThreadChoice` in
// `hide-core/src/model/session_thread.rs`); this decides what a slot says of
// it and which menu rows it checks and marks.

import type { DeskAgent, DeskChoice, ThreadChoice, ThreadChoiceValue } from "./snapshot";

/**
 * What a slot shows of one field: the listed value it runs with, which its
 * menu checks (null where nothing named it yet), that value's name, and the
 * row the agent runs by default (`byDefault`), which its menu marks.
 */
export type ShownChoice = { value: string | null; label: string | null; byDefault: string | null };

type ChoiceLists = Pick<DeskAgent, "models" | "efforts" | "profiles" | "model_list">;

function accountLists(agent: ChoiceLists, profile: string | null) {
  const other = profile === null ? null : agent.profiles?.find((one) => one.id === profile);
  // Computers before per-profile ACP reads only send the agent's lists.
  const separate = profile !== null && (agent.model_list !== undefined || other?.model_list !== undefined);
  const models = separate ? (other?.models ?? []) : agent.models;
  const efforts = separate ? (other?.efforts ?? []) : agent.efforts;
  return { models, efforts, other };
}

/** An automation names its account. Historical model lines carry only ids,
 * so they can use a label from any saved list without offering its choices. */
export function deskChoiceLabel(agents: readonly DeskAgent[], field: "models" | "efforts", id: string | null, profile?: string | null): string | null {
  if (id === null) return null;
  const label = (list?: readonly DeskChoice[]) => list?.find((one) => one.id === id)?.label;
  for (const agent of agents) {
    const own = label(accountLists(agent, profile ?? null)[field]);
    if (own !== undefined) return own;
  }
  if (profile === undefined) {
    for (const agent of agents) {
      for (const account of agent.profiles ?? []) {
        const name = label(account[field]);
        if (name !== undefined) return name;
      }
    }
  }
  return id;
}

/** An entry of a list a bar offers, and the model a session started with it records where that is not its id (`runs`). */
type Listed = { readonly id: string; readonly runs?: string };

/**
 * The entry of `listed` that `value` names: itself, or the entry a session
 * started with records as `value` (Claude Code's `opus` runs as
 * `claude-opus-5-5`), else `value` as written.
 */
export function listedId(listed: readonly Listed[], value: string): string {
  if (listed.some((one) => one.id === value)) return value;
  return listed.find((one) => one.runs === value)?.id ?? value;
}

/**
 * What a slot shows of one field of the session's choice, by where it came
 * from, the same rule for every agent, both slots and both bars: a value
 * picked in Hide is the session's, and one a reply ran with is what the
 * default ran, so its row is the default's; one only recorded, or none, names
 * nothing, so no name a reply has not shown is put on the bar. `said` is the
 * default the agent's CLI says, which marks its row where no reply showed it.
 */
export function shownValue(choice: ThreadChoiceValue | undefined, listed: readonly Listed[], label: (id: string) => string, said: string | null): ShownChoice {
  if (!choice || choice.from === "recorded") return { value: null, label: null, byDefault: said };
  const id = listedId(listed, choice.value);
  return { value: id, label: label(id), byDefault: choice.from === "picked" ? said : id };
}

/** The entry some agents list for their own default (Claude Code's `Default (recommended)`), which names no model. */
const DEFAULT_ENTRY = "default";

/** A slot of a bot box's bar: what it shows, the rows its menu lists, and what a press on one sends. */
export type BoxSlot = ShownChoice & { choices: readonly DeskChoice[]; sends: (id: string) => string };

/**
 * One slot of a bot box's bar. The agent's own entry for its default is one
 * row with the model it runs once that is known: the entry leaves the list, a
 * pick of it reads as that row, and a press on that row sends the entry, so
 * the agent goes back to choosing by itself.
 */
function boxSlot(listed: readonly DeskChoice[], choice: ThreadChoiceValue | undefined, said: string | null): BoxSlot {
  const label = (id: string) => listed.find((one) => one.id === id)?.label ?? id;
  const left = choice?.from === "picked" && choice.value === DEFAULT_ENTRY;
  const shown = left ? { value: said ?? DEFAULT_ENTRY, label: said === null ? null : label(said), byDefault: said } : shownValue(choice, listed, label, said);
  const folds = listed.some((one) => one.id === DEFAULT_ENTRY) && listed.some((one) => one.id === shown.byDefault);
  return { ...shown, choices: folds ? listed.filter((one) => one.id !== DEFAULT_ENTRY) : listed, sends: (id) => (folds && id === shown.byDefault ? DEFAULT_ENTRY : id) };
}

/**
 * The model and effort slots of a bot box's bar. The defaults it marks are
 * what the agent's CLI says of the account the box runs in: the built-in
 * one's stand on the lists' own rows, another profile's on that profile.
 */
export function boxSlots(agent: ChoiceLists, choice: ThreadChoice, profile: string | null): { model: BoxSlot; effort: BoxSlot } {
  const { models, efforts, other } = accountLists(agent, profile);
  const said = other === null ? models.find((one) => one.cli_default)?.id : other?.cli_default_model;
  const model = boxSlot(models, choice.model, offered(models, said));
  // A slot that names no model yet has none picked, so the default runs, at that model's own effort.
  const runs = model.value ?? model.byDefault;
  const effort = runs === null ? undefined : other === null ? agent.models.find((one) => one.id === runs)?.default_effort : other?.default_efforts?.[runs];
  return { model, effort: boxSlot(efforts, choice.effort, offered(efforts, effort)) };
}

/** `said` where the list holds a row for it, which the agent's own entry for its default is not. */
function offered(listed: readonly DeskChoice[], said: string | undefined): string | null {
  return said !== undefined && said !== DEFAULT_ENTRY && listed.some((one) => one.id === said) ? said : null;
}
