import type { ReactNode } from "react";
import { AgentMark, ProfileBadge } from "./AgentMark";
import { useAgentLogosShown } from "./agentLogoMode";
import { BotFace } from "./components/bot-mark";
import type { TabAgent } from "./snapshot";

/**
 * An agent tab's mark: its status, then its logo while logos are shown or an
 * ⌥ hold peeks at them (PRD agent-logo-view-mode B7, B13), wearing the profile
 * badge of a profile agent, which stands alone while logos are hidden (PRD
 * agent-profiles B17), or the face of the 전체-mode bot that started the agent
 * in front (`bot`), which stands alone the same way; a tab with no agent is the neutral `>_` in both modes.
 */
export function TabMark({ status, kind, bot = null, profile = null, lead = null }: {
  /** The agent's status mark, which stands first; null for a tab with no agent. */
  status: ReactNode;
  kind: string | null | undefined;
  bot?: string | null;
  profile?: TabAgent["profile"] | null;
  /** A mark that stands for the work in place of the agent's logo (a Conductor's mission mark in a bot thread's tab). */
  lead?: ReactNode;
}) {
  const shown = useAgentLogosShown();
  if (lead) return <>{status}{lead}</>;
  if (status && !shown) return <>{status}{bot ? <BotFace name={bot} size="mark" /> : profile ? <ProfileBadge profile={profile} standalone /> : null}</>;
  return <>{status}<AgentMark kind={kind} bot={bot} profile={profile} /></>;
}
