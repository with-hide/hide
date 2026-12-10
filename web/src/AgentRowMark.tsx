import { AgentMark, HideMark, ProfileBadge, type BadgeGround } from "./AgentMark";
import { BotFace, type DeskBotFaceOf } from "./components/bot-mark";
import { AutomationMark, type AutomationBadge } from "./components/automation-mark";
import { useAgentLogosShown } from "./agentLogoMode";

// Kept apart from AgentMark.tsx, which the phone bundle also imports: the phone
// has no shell store, and this reads it (and the keyboard's hold) to decide.

/**
 * The mark a list row or an agent tab draws before its title, when the
 * operator's view mode shows logos or an ⌥ hold peeks at them (PRD
 * agent-logo-view-mode D-04, D-05); hidden, the row draws nothing here, and a
 * Hide AI-started row stands on its owl alone, as before, and a profile
 * agent's row on its profile badge alone (PRD agent-profiles B17), and a row a
 * 전체-mode bot started (`bot`, its name) on that bot's face. `hideAi`
 * is set for a Hide AI row, which is never in a project's tree (PRD
 * hide-ai-work-home); `profile` for an agent that runs with a profile other
 * than its built-in default; `automation` for a run an automation started,
 * which wears the repeat arrow or the clock where the logo stands, alone while
 * logos are hidden (operator decision 2026-12-02). `threadBot` is the Hide Bot whose thread the row's session is
 * the work of, or whose thread handed a mission's Conductor off: its face stands in the logo's place, logos shown or hidden
 * (operator 2026-12-10).
 */
export function AgentRowMark({ kind, automation = null, hideAi = null, bot = null, profile = null, threadBot = null }: { kind: string | null | undefined; automation?: AutomationBadge | null; hideAi?: BadgeGround | null; bot?: string | null; profile?: string | null; threadBot?: DeskBotFaceOf | null }) {
  const shown = useAgentLogosShown();
  if (threadBot) return <span className="flex shrink-0" data-agent-mark-thread-bot=""><BotFace bot={threadBot} size="mark" /></span>;
  if (shown) return <AgentMark kind={kind} automation={automation} hideAi={hideAi} bot={bot} profile={profile} />;
  if (automation) return <AutomationMark kind={automation} />;
  if (hideAi) return <HideMark className="size-(--size-agent-badge-compact)" />;
  if (bot) return <BotFace name={bot} size="mark" />;
  return profile ? <ProfileBadge profile={profile} standalone /> : null;
}
