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
 * The model and effort slots of a bot box's bar. What the CLI says of its
 * defaults is its built-in account's (`cli_default`, `default_effort`), so a
 * box on another profile marks only what a reply ran with.
 */
export function boxSlots(agent: Pick<DeskAgent, "models" | "efforts">, choice: ThreadChoice, profile: string | null): { model: BoxSlot; effort: BoxSlot } {
  const own = profile === null;
  const model = boxSlot(agent.models, choice.model, (own && agent.models.find((one) => one.cli_default && one.id !== DEFAULT_ENTRY)?.id) || null);
  const runs = agent.models.find((one) => one.id === model.value);
  const effort = own ? runs?.default_effort : undefined;
  return { model, effort: boxSlot(agent.efforts, choice.effort, agent.efforts.some((one) => one.id === effort) ? effort! : null) };
}
