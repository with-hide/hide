// Settings › Agents' 직접 추가 group and the bot box's agent menu read the agents definition files add from one place
// (mission-164): `status.agent_definitions`, the core's machine's. What each row shows and which agents the menu dims are
// decided here, so the two never read the same row two ways.

import type { TFunction } from "i18next";
import { useMemo } from "react";
import { useInterfaceTranslation } from "./i18n/client";
import { agentProductName } from "./agentAdapters";
import { kitWhyText } from "./kitWhy";
import type { AddedAgent, AgentCopy, AgentDefinitions, MachineAgentProfiles } from "./snapshot";
import { useShellStore } from "./store";

/** One row of the 직접 추가 group: an agent a file adds, or a file Hide left out, in the same shape. */
export type AddedRow =
  | { kind: "agent"; agent: AddedAgent; state: AddedState; /** What keeps Hide from starting a copy, or from talking to one it starts; null with nothing to say. */ start: string | null }
  | { kind: "left_out"; file: string; path: string | null; reason: string };

/**
 * What an added agent's row says after its name: `talk` its 대화 badge (its test passed), `testing` while its test runs,
 * `failed` the failed line with 다시 시험 (none while Hide Bot is off, which tests nothing) and the reason under it (a test that failed, or one Hide could not run, such as
 * a program not on this machine), and `none` for an agent that talks to no bot (no `[acp]`) or is switched off.
 */
export type AddedState = { kind: "talk" } | { kind: "testing" } | { kind: "failed"; reason: string; retest: boolean } | { kind: "none" };

/** Why a test failed in the agent's own words, or why Hide could not run it in the operator's language. */
function testReason(talk: NonNullable<AddedAgent["talk"]>, t: TFunction<"translation">): string {
  if (talk.test === "untested" && talk.cause === "program_missing") return t("agents.added.cause.program_missing", { program: talk.reason ?? "" });
  if (talk.test === "untested" && talk.cause === "bot_off") return t("agents.added.cause.bot_off");
  return talk.reason ?? "";
}

export function addedState(agent: AddedAgent, t: TFunction<"translation">): AddedState {
  const talk = agent.talk;
  if (talk === null || !agent.on) return { kind: "none" };
  switch (talk.test) {
    case "passed":
      return { kind: "talk" };
    case "pending":
      return { kind: "testing" };
    case "failed":
    case "untested":
      // While Hide Bot is off Hide starts no agent, so 다시 시험 would only be refused.
      return { kind: "failed", reason: testReason(talk, t), retest: talk.cause !== "bot_off" };
  }
}

/**
 * What a copy's row says of its start: why Hide only recognizes it, with what its file would add, or, for one Hide starts, why
 * its hook is not in its folder yet (its program is not on this machine, or has not made the folder). Null for a copy that is
 * ready and for an agent that is no copy.
 */
function copyStart(copy: AgentCopy | undefined, profiles: MachineAgentProfiles | null, t: TFunction<"translation">): string | null {
  if (!copy) return null;
  const base = agentProductName(copy.based_on);
  if (copy.start === "no_folder") return t("agents.added.copy.no_folder", { base });
  if (copy.start === "base_unsupported") return t("agents.added.copy.base_unsupported", { base });
  const hook = profiles?.profiles.find((profile) => profile.kind === copy.id)?.hook;
  return hook && hook.state !== "installed" ? kitWhyText(hook.why, t) : null;
}

/** The group's rows: each agent in the catalog's order, then each file Hide left out; `profiles` is the core's machine's list, which holds each copy it starts. */
export function addedRows(definitions: AgentDefinitions | null | undefined, profiles: MachineAgentProfiles | null, t: TFunction<"translation">): AddedRow[] {
  if (!definitions) return [];
  return [
    ...(definitions.added ?? []).map((agent): AddedRow => ({ kind: "agent", agent, state: addedState(agent, t), start: copyStart(definitions.copies?.find((copy) => copy.id === agent.id), profiles, t) })),
    ...definitions.rejected.map((rejected): AddedRow => ({ kind: "left_out", file: rejected.file, path: rejected.path ?? null, reason: rejected.reason })),
  ];
}

/**
 * The added agents a bot's agent menu lists dimmed, each with why it cannot be picked: one that names no `[acp]`
 * (`대화는 못 해요`), and one whose test failed or could not run, with the test's reason. One switched off is not
 * listed, as a built-in agent switched off is not; one whose test passed or runs is the menu's own row.
 */
export function unableAgents(definitions: AgentDefinitions | null | undefined, t: TFunction<"translation">): { id: string; label: string; reason: string }[] {
  return (definitions?.added ?? []).flatMap((agent) => {
    if (!agent.on) return [];
    if (agent.talk === null) return [{ id: agent.id, label: agent.name, reason: t("agents.added.cannotTalk") }];
    const state = addedState(agent, t);
    return state.kind === "failed" ? [{ id: agent.id, label: agent.name, reason: state.reason || t("agents.added.failed") }] : [];
  });
}

/** What Hide Bot is asked to add an agent named `name`: the dialog shows it, copies it and sends it as written. */
export function addAgentPrompt(name: string, t: TFunction<"translation">): string {
  return t("agents.add.prompt", { name: name.trim(), interpolation: { escapeValue: false } });
}

/** `unableAgents` of the core's definitions as the window's store holds them now, for a bot box's agent menu. */
export function useUnableAgents(): { id: string; label: string; reason: string }[] {
  const { t } = useInterfaceTranslation();
  const definitions = useShellStore((s) => s.rest?.status?.agent_definitions);
  return useMemo(() => unableAgents(definitions, t), [definitions, t]);
}
