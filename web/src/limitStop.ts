// What a pane its account's usage limit stopped says, and where `이어하기` can take its conversation
// (docs/ui-behavior/pane-asks.md, An agent at its usage limit). Pure, so the rules read and test on their own;
// `PaneContinue.tsx` draws them.

import type { TFunction } from "i18next";
import { BUILT_IN_PROFILE, ownAgentUsage, startItems, type StartItem } from "./agentProfiles";
import { paneDevice } from "./agentReference";
import type { UsageSnapshot } from "./generated/hided-ws";
import type { InterfaceLanguage } from "./i18n/locale";
import type { AgentRow, SnapshotRest } from "./snapshot";
import { resetTime } from "./usage";

type T = TFunction<"translation">;

/** The other accounts of the agent on its machine the core says its conversation can go to, in the machine's order, with what each has left. */
export function continueAccounts(rest: SnapshotRest | null, usage: UsageSnapshot | null, agent: AgentRow, now: number): StartItem[] {
  const elsewhere = agent.limit_stop?.elsewhere ?? [];
  return startItems(rest, paneDevice(rest, agent.pane_id), usage, now).items.filter((item) => item.kind === agent.agent_kind && elsewhere.includes(item.profile));
}

/** When the account's used-up window opens again, the last of them when several are; null when no reading says. */
export function limitOpensAt(rest: SnapshotRest | null, usage: UsageSnapshot | null, agent: AgentRow, now: number): number | null {
  const current = agent.limit_stop?.current;
  // The usage read is this machine's alone.
  const row = current && usage?.nodes[0]?.node === paneDevice(rest, agent.pane_id) ? ownAgentUsage(usage, agent.agent_kind) : null;
  if (!row) return null;
  const cell = current === BUILT_IN_PROFILE ? row.limits : row.profiles?.find((profile) => profile.id === current)?.limits;
  if (cell?.state !== "reading") return null;
  const spent = cell.value.windows.flatMap(({ outcome }) => (outcome.state === "open" && outcome.used_percent >= 100 && outcome.resets_at_s * 1000 > now ? [outcome.resets_at_s * 1000] : []));
  return spent.length > 0 ? Math.max(...spent) : null;
}

/** What the row says: why the last move did not happen, else the limit and when it opens again. */
export function limitWords(t: T, language: InterfaceLanguage, agent: AgentRow, opensAt: number | null, now: number): string {
  const failed = agent.limit_stop?.failed;
  if (failed) {
    const name = failed.to ?? t("agentProfiles.builtIn");
    switch (failed.code) {
      case "agent_switch_unsent_text": return t("agents.continue.failed.unsent");
      case "profile_signed_out":
      case "agent_switch_sign_in": return t("agents.continue.failed.signIn", { name });
      default: return t("agents.continue.failed.other", { name });
    }
  }
  if (agent.limit_stop?.spent) return t("agents.continue.spent");
  return opensAt === null ? t("agents.screen.usage_limit") : t("agents.continue.until", { time: resetTime(language, opensAt, new Date(now)) });
}
