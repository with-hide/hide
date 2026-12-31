import { accountName } from "./accountName";
import { AgentLogo } from "./AgentLogo";
import { useInterfaceTranslation } from "./i18n/client";
import { BotFace } from "./components/bot-mark";
import { AutomationBadge } from "./components/automation-mark";
import hideMark from "./assets/hide-mark.png";
import { cn } from "./lib/utils";

// The agent's own mark: the logo of each supported agent (agentLogos.ts picks it
// from the adapter, the one rule every surface shares) and a neutral terminal
// mark for a tab of plain shells or an agent Hide does not know. The mark never
// carries the name alone; every caller also gives the full identity in its
// tooltip and label.

/** The panel a badge sits on, so its ring is that panel's colour (the sidebar's, or a Tools column's card). */
export type BadgeGround = "sidebar" | "card";

const GROUND: Record<BadgeGround, string> = { sidebar: "bg-sidebar", card: "bg-card" };

/**
 * Hide's own mark, the owl face at a small size: the mark a Hide AI-started
 * row draws beside its status mark in the place of the provider logo while
 * logos are hidden (PRD agent-mark-quiet D-04), and (as `HideAiBadge`) the
 * badge a shown logo wears. The full
 * square mark is used at every size (docs/BRAND.md); decorative, because the
 * words `Hide AI` stand beside it or in the row's name.
 */
export function HideMark({ className = "" }: { className?: string }) {
  return <img src={hideMark} alt="" aria-hidden="true" data-hide-mark="true" className={cn("shrink-0 rounded-xs object-contain", className)} />;
}

/** The 11 badge on a provider icon's lower-right corner: Hide AI started this agent (PRD hide-ai-origin-mark D-04). */
function HideAiBadge({ ground }: { ground: BadgeGround }) {
  return (
    <span
      aria-hidden="true"
      data-hide-ai-badge="true"
      className={cn("pointer-events-none absolute -right-(--size-hairline) -bottom-(--size-hairline) flex size-(--size-hide-badge) items-center justify-center rounded-xs", GROUND[ground])}
    >
      <HideMark className="size-(--size-hide-badge-mark)" />
    </span>
  );
}

/** The letter an account's badge carries: its name's first, upper-cased where its script has case. */
export function profileInitial(profile: string): string {
  return (Array.from(profile.trim())[0] ?? "").toLocaleUpperCase();
}

/**
 * The badge of an agent that runs in another account than the operator's
 * default there (PRD agent-profiles B17): its name's first letter, on the
 * logo's lower-right corner where the Hide AI badge sits, or standing alone
 * in the logo's place while logos are hidden. Decorative: the caller's hover
 * and accessible name say the agent and the profile (`Claude Code · work`).
 */
export function ProfileBadge({ profile, standalone = false }: { profile: string; standalone?: boolean }) {
  const { t } = useInterfaceTranslation();
  return (
    <span
      aria-hidden="true"
      data-profile-badge={profile}
      className={cn(
        "pointer-events-none flex h-(--size-hide-badge) min-w-(--size-hide-badge) shrink-0 items-center justify-center rounded-xs bg-raised px-(--size-hairline) text-(length:--text-badge) leading-none font-semibold text-foreground ring-1 ring-border",
        !standalone && "absolute -right-(--size-hairline) -bottom-(--size-hairline)",
      )}
    >
      {profileInitial(accountName(t, profile))}
    </span>
  );
}

/** A bot's owl on a provider icon's lower-right corner: a bot in 전체 mode started this agent, which is the operator's work. */
function BotBadge({ bot }: { bot: string }) {
  return <BotFace name={bot} size="badge" className="pointer-events-none absolute -right-(--size-hairline) -bottom-(--size-hairline)" />;
}

/**
 * The agent's mark. `automation` marks a run an automation started: the
 * provider's icon wears the bolt (`AutomationBadge`).
 * `hideAi` marks an agent Hide AI started: the provider's icon wears the
 * badge. `bot` names the 전체-mode bot that started it, and the icon wears
 * that bot's owl. `profile` names the account it runs in when that is not
 * the operator's default there, and the icon wears its badge instead; the badges
 * share one corner, in that order, so an automation's, a Hide AI or a bot's
 * agent keeps who started it and names its profile in words only. A badge is
 * part of the row's name through the caller's accessible name, never carried
 * here (D-09).
 */
export function AgentMark({ kind, className = "", automation = false, hideAi = null, bot = null, profile = null }: { kind: string | null | undefined; className?: string; automation?: boolean; hideAi?: BadgeGround | null; bot?: string | null; profile?: string | null }) {
  const badge = automation ? <AutomationBadge className="absolute -right-(--size-hairline) -bottom-(--size-hairline) size-(--size-hide-badge) ring-1 ring-background" /> : hideAi ? <HideAiBadge ground={hideAi} /> : bot ? <BotBadge bot={bot} /> : profile ? <ProfileBadge profile={profile} /> : null;
  if (!badge) return <AgentLogo kind={kind} className={className} />;
  return (
    <span data-agent-mark-badged="true" className="relative inline-flex shrink-0">
      <AgentLogo kind={kind} className={className} />
      {badge}
    </span>
  );
}
