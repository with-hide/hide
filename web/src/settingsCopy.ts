// Copying this window's computer's settings onto the computer it shows
// (mission-121, docs/ui-behavior/settings.md, Copying settings from the
// window's computer). The core owns the copy: the server's core asks the
// window's computer for its settings, compares each item with its own and
// writes the chosen ones (`status.settings_copy`, by the window's computer's
// key). This module only reads that copy for the screen: which rows go in
// which group, which start chosen, what each row says, and how a copy ended.

import type { TFunction } from "i18next";
import { agentProductName } from "./agentAdapters";
import type { Peer } from "./pairing";
import type { MissionScope, MissionStrength, StoreRefusalCause, StoreSource } from "./snapshot";
import { refusalText } from "./settings/skillsMcp";
import { accentNameOf } from "./theme";

type Translate = TFunction<"translation">;

/** One part of the settings a copy carries, in the preview's order (`contracts/snapshot-wire-enums.json`: `settings_copy_item`). */
export type SettingsCopyItem = "appearance" | "mission" | "models" | "hide_ai" | "sleep_after" | "issue_link" | "labs" | "skills" | "agents" | "profiles";

type AiItem = { agent: string; profile?: string | null; model: string };

/** The window's computer's settings, as its core handed them (hide-core `settings_copy::Settings`); an item it could not say is absent. */
export type CopiedSettings = {
  appearance?: { color_theme: "hide" | "neutral"; theme: "system" | "light" | "dark"; accent_hex: string; font_size: number; terminal_font_size: number; terminal_font_family: string; rail_counts_shown: boolean };
  mission?: { concurrency: number; default_scope: MissionScope; clean_merged: boolean; default_strength: MissionStrength };
  models?: { agent: string; profile?: string | null; model?: string | null; effort?: string | null; purpose: string }[];
  hide_ai?: { enabled: boolean; runs_on?: AiItem | null; fallback: AiItem[] };
  sleep_after?: { hours: number | null };
  issue_link?: { closes_instruction: boolean };
  labs?: { desk: boolean };
  /** Its store of skills and MCP servers, with no file and no key value (hide-core `settings_copy::StoreItem`). */
  skills?: { kind: "skill" | "mcp"; name: string; source: StoreSource; on: boolean; off_for?: string[]; digest: string }[];
  agents?: { agent: string; on: boolean }[];
  profiles?: { agent: string; name: string; account?: string | null; program?: string | null; variables: string[] }[];
};

/** One item of the store that did not arrive on the server, with the store's own reason. */
export type SettingsCopyNotCopied = { kind: "skill" | "mcp"; name: string; cause: StoreRefusalCause };

/**
 * One row of the preview: whether the server has it the same already, how a chosen one ended, and the agents it cannot turn on there;
 * for `skills` once it failed, each item that did not arrive, or why the whole row failed (`settings_copy_row_failure`).
 */
export type SettingsCopyRow = {
  item: SettingsCopyItem;
  same: boolean;
  outcome: "copied" | "failed" | null;
  not_installed?: string[];
  not_copied?: SettingsCopyNotCopied[];
  failure?: "connection_ended" | "failed";
};

/** What is left to do on the server, each read from what it already knows (`settings_copy_follow_up`). */
export type SettingsCopyFollowUp =
  | { kind: "agent_sign_in"; agent: string }
  | { kind: "profile_variable"; agent: string; profile: string; variable: string }
  | { kind: "code_host_sign_in"; host: string; command: string }
  | { kind: "mcp_key"; server: string; key: string };

/** One computer's copy onto the server (`status.settings_copy[<its key>]`). */
export type SettingsCopy = {
  state: "asking" | "offered" | "failed" | "applying" | "applied";
  from: CopiedSettings | null;
  rows: SettingsCopyRow[];
  follow_ups: SettingsCopyFollowUp[];
};

/** The items copied and then finished on the server: an MCP server's and a profile's key values are typed again there, an agent signs in there. */
const FINISHED_THERE: readonly SettingsCopyItem[] = ["skills", "agents", "profiles"];

/**
 * The computer whose window shows this screen, when it may copy its settings
 * here: a screen of the window's own computer has no viewer key, and a
 * computer whose build or this one's does not copy, or that is not
 * connected, offers nothing.
 */
export function copyingPeer(peers: readonly Peer[] | undefined, viewerKey: string | null): Peer | null {
  if (!viewerKey) return null;
  return peers?.find((peer) => peer.key === viewerKey && peer.connected && peer.settings_copy === true) ?? null;
}

/** The preview's two groups of rows, each in the core's order: copied as is, and copied then finished on the server. */
export function copyGroups(rows: readonly SettingsCopyRow[]): { asIs: SettingsCopyRow[]; finish: SettingsCopyRow[] } {
  return {
    asIs: rows.filter((row) => !FINISHED_THERE.includes(row.item)),
    finish: rows.filter((row) => FINISHED_THERE.includes(row.item)),
  };
}

/** What the preview starts with chosen: every item the server does not have the same already. */
export function firstChoice(rows: readonly SettingsCopyRow[]): SettingsCopyItem[] {
  return rows.filter((row) => !row.same).map((row) => row.item);
}

/** The items a copy sends: the chosen ones the preview still lists and does not have the same already, in its order. */
export function chosenItems(rows: readonly SettingsCopyRow[], chosen: ReadonlySet<SettingsCopyItem>): SettingsCopyItem[] {
  return rows.filter((row) => !row.same && chosen.has(row.item)).map((row) => row.item);
}

/** How the chosen items ended: those copied and those that failed, each in the preview's order. */
export function copyOutcome(rows: readonly SettingsCopyRow[]): { copied: SettingsCopyItem[]; failed: SettingsCopyItem[] } {
  return {
    copied: rows.filter((row) => row.outcome === "copied").map((row) => row.item),
    failed: rows.filter((row) => row.outcome === "failed").map((row) => row.item),
  };
}

/** One profile with values left to type on the server, its variables in the core's order. */
export type ProfileFollowUp = { agent: string; profile: string; variables: string[] };

/** One MCP server the copy brought with keys left to type on the server, in the core's order. */
export type McpFollowUp = { server: string; keys: string[] };

/**
 * What is left to do on the server, as the result lists it: each sign-in on
 * its own line, and a profile's or an MCP server's empty keys on one line
 * each.
 */
export function followUpLines(
  followUps: readonly SettingsCopyFollowUp[],
): ({ kind: "agent_sign_in"; agent: string } | { kind: "code_host_sign_in"; host: string; command: string } | ({ kind: "profile" } & ProfileFollowUp) | ({ kind: "mcp" } & McpFollowUp))[] {
  const lines: ReturnType<typeof followUpLines> = [];
  for (const followUp of followUps) {
    if (followUp.kind === "profile_variable") {
      const line = lines.find((row) => row.kind === "profile" && row.agent === followUp.agent && row.profile === followUp.profile);
      if (line?.kind === "profile") line.variables.push(followUp.variable);
      else lines.push({ kind: "profile", agent: followUp.agent, profile: followUp.profile, variables: [followUp.variable] });
      continue;
    }
    if (followUp.kind === "mcp_key") {
      const line = lines.find((row) => row.kind === "mcp" && row.server === followUp.server);
      if (line?.kind === "mcp") line.keys.push(followUp.key);
      else lines.push({ kind: "mcp", server: followUp.server, keys: [followUp.key] });
      continue;
    }
    lines.push(followUp);
  }
  return lines;
}

/**
 * Why a chosen item failed, one line each: for `skills`, each item that did
 * not arrive with the store's own reason ("foo · 저장소를 읽지 못했어요") and then
 * what of the store did arrive, or a connection that ended; anything else
 * the one line every failed item has.
 */
export function failedWords(row: SettingsCopyRow, from: CopiedSettings | null, server: string, t: Translate): string[] {
  if (row.failure === "connection_ended") return [t("settingsCopy.connectionEnded", { machine: server })];
  const missing = row.not_copied ?? [];
  if (missing.length === 0) return [t("settingsCopy.itemFailed")];
  const arrived = (from?.skills ?? []).filter((item) => !missing.some((left) => left.kind === item.kind && left.name === item.name));
  const rest = storeCounts(arrived, t);
  return [...missing.map((item) => `${item.name} · ${refusalText(item.cause, t)}`), ...(rest ? [t("settingsCopy.skills.rest", { counts: rest })] : [])];
}

/** How many skills and MCP servers `items` holds ("스킬 12개 · MCP 3개"), or null for none. */
function storeCounts(items: readonly { kind: "skill" | "mcp" }[], t: Translate): string | null {
  const skills = items.filter((row) => row.kind === "skill").length;
  const mcps = items.length - skills;
  const counts = [skills > 0 ? t("settingsCopy.skills.skills", { count: skills }) : null, mcps > 0 ? t("settingsCopy.skills.mcps", { count: mcps }) : null].filter(Boolean);
  return counts.length === 0 ? null : counts.join(" · ");
}

/** An item's name in the preview and the result. */
export function itemLabel(item: SettingsCopyItem, t: Translate): string {
  return t(`settingsCopy.item.${item}`);
}

/** A list of names as one line: "화면, 미션, 봇". */
export function nameList(names: readonly string[], t: Translate): string {
  return names.join(t("settingsCopy.separator"));
}

/** The footer's line of what the preview left out as already the same: their names while there are two at most, else their count. */
export function sameNote(same: readonly string[], t: Translate): string {
  return same.length <= 2 ? t("settingsCopy.sameNote", { items: nameList(same, t) }) : t("settingsCopy.sameCount", { count: same.length });
}

/** An agent named as the start panel names it, with its profile and model after it when it has them: "Claude Code · work · opus". */
function agentWords(agent: string, profile: string | null | undefined, model: string | null | undefined): string {
  return [agentProductName(agent), profile, model].filter((part): part is string => Boolean(part)).join(" · ");
}

/** An accent as Settings names it ("강조색 라임"), or the stored value itself when no choice names it. */
function accentWords(hex: string, t: Translate): string {
  const name = accentNameOf(hex);
  return t("settings.accentName", { name: name ? t(`settings.accent.${name}`) : hex.toUpperCase() });
}

/** What the window's computer has for one item, in a few words: what the row says will land on the server. */
export function rowWords(item: SettingsCopyItem, from: CopiedSettings, t: Translate): string {
  const on = (value: boolean) => t(value ? "settingsCopy.on" : "settingsCopy.off");
  switch (item) {
    case "appearance": {
      const look = from.appearance;
      if (!look) return "";
      return [
        t(`settings.colorTheme.${look.color_theme}`),
        t(`settings.theme.${look.theme}`),
        accentWords(look.accent_hex, t),
        t("settingsCopy.appearance.text", { size: look.font_size }),
        t("settingsCopy.appearance.terminal", { size: look.terminal_font_size }),
        look.terminal_font_family || t("settings.terminalFontDefault"),
      ].join(" · ");
    }
    case "mission": {
      const mission = from.mission;
      if (!mission) return "";
      return [
        t("settingsCopy.mission.concurrency", { count: mission.concurrency }),
        t(`conductor.scope.${mission.default_scope}`),
        t(`mission.strength.${mission.default_strength}`),
        mission.clean_merged ? t("conductor.cleanMerged") : null,
      ]
        .filter(Boolean)
        .join(" · ");
    }
    case "models": {
      const models = from.models ?? [];
      if (models.length === 0) return t("settingsCopy.none");
      return `${t("settingsCopy.count", { count: models.length })} · ${nameList(models.map((row) => agentWords(row.agent, row.profile, row.model)), t)}`;
    }
    case "hide_ai": {
      const ai = from.hide_ai;
      if (!ai || !ai.enabled) return on(false);
      const runsOn = ai.runs_on ? agentWords(ai.runs_on.agent, ai.runs_on.profile, ai.runs_on.model) : t("settingsCopy.hideAi.unchosen");
      if (ai.fallback.length === 0) return runsOn;
      return t("settingsCopy.hideAi.fallback", { runsOn, fallback: nameList(ai.fallback.map((row) => agentWords(row.agent, row.profile, row.model)), t) });
    }
    case "sleep_after": {
      const hours = from.sleep_after?.hours ?? null;
      return hours === null ? t("settings.sleep.never") : t("settingsCopy.sleepAfter", { count: hours });
    }
    case "issue_link":
      return `${t("issueSettings.closesInstruction")} · ${on(from.issue_link?.closes_instruction ?? false)}`;
    case "labs":
      return `${t("desk.settings.use")} · ${on(from.labs?.desk ?? false)}`;
    case "skills":
      return storeCounts(from.skills ?? [], t) ?? t("settingsCopy.none");
    case "agents": {
      const turnedOn = (from.agents ?? []).filter((row) => row.on).map((row) => agentProductName(row.agent));
      return turnedOn.length === 0 ? t("settingsCopy.agents.noneOn") : t("settingsCopy.agents.on", { agents: nameList(turnedOn, t) });
    }
    case "profiles": {
      const profiles = from.profiles ?? [];
      return profiles.length === 0 ? t("settingsCopy.none") : nameList(profiles.map((row) => row.name), t);
    }
  }
}

/** The row's second line, in the follow-up color: what is finished on the server, or why an agent cannot be turned on there. */
export function rowFollowUp(row: SettingsCopyRow, from: CopiedSettings, server: string, t: Translate): string | null {
  if (row.item === "agents" && row.not_installed && row.not_installed.length > 0) {
    return t("settingsCopy.agents.notInstalled", { agents: nameList(row.not_installed.map((agent) => agentProductName(agent)), t), machine: server });
  }
  if (row.item === "skills" && (from.skills ?? []).some((item) => item.kind === "mcp")) {
    return t("settingsCopy.skills.mcpKeys", { machine: server });
  }
  if (row.item === "profiles" && (from.profiles ?? []).some((profile) => profile.variables.length > 0)) {
    return t("settingsCopy.profiles.keys", { machine: server });
  }
  return null;
}
