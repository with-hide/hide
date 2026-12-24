// What a bar shows of the model and the effort a session runs with: one rule
// for a pane's session bar and a Hide Bot thread's box bar, on the desktop and
// on the phone. A start that names none reads in the same words
// (`components/agent-picker.tsx`, `DefaultWords`). The core says where each value came from (`ThreadChoice` in
// `hide-core/src/model/session_thread.rs`); this decides what a slot says of
// it and which menu row it marks.

import type { TFunction } from "i18next";
import type { ThreadChoiceValue } from "./snapshot";

/**
 * What a slot shows of one field: the listed value it runs with (null for the
 * agent's default with no reply that showed it), what the bar says of it
 * (`기본 · Opus 5.5` for the model the default ran), and the row the agent's
 * default ran (`byDefault`), which its menu marks `기본`.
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
 * picked in Hide is the session's (`Sonnet 5.5`); one a reply ran with is the
 * default's, shown beside it (`기본 · Opus 5.5`) and marked `기본` in the
 * menu (`byDefault`); one only recorded, or none, is the default alone, so no
 * name a reply has not shown is put on the bar.
 */
export function shownValue(choice: ThreadChoiceValue | undefined, listed: readonly Listed[], label: (id: string) => string, t: TFunction<"translation">): ShownChoice {
  if (!choice || choice.from === "recorded") return { value: null, label: null, byDefault: null };
  const id = listedId(listed, choice.value);
  if (choice.from === "picked") return { value: id, label: label(id), byDefault: null };
  return { value: id, label: t("desk.bar.defaultIs", { value: label(id) }), byDefault: id };
}
