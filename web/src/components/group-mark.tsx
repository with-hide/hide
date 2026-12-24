import { BriefcaseBusinessIcon } from "lucide-react";
import type { AgentGroupSnapshot } from "../generated/snapshot";
import type { MenuSymbol } from "./menu-symbols";
import { cn } from "../lib/utils";
import { isBotGroup, useBotOf } from "../threadTabs";
import { BotFace, HideBotFace } from "./bot-mark";

/**
 * A tab group's mark wherever the group is named (the tab bar's group
 * selector and its list, the sidebar's group line, a tab's Move to group
 * list, the last two through `groupSymbol`): the briefcase for the operator's own
 * group, and for a bot's group its bot's face (Hide's for a core before one
 * group per bot, whose one such group was Hide Bot's), the diamond in a menu.
 */
export function GroupMark({ group, className }: { group: Pick<AgentGroupSnapshot, "role" | "bot"> | null | undefined; className?: string }) {
  const botGroup = group && isBotGroup(group) ? group : null;
  const bot = useBotOf(botGroup?.bot ?? null);
  if (botGroup) return <span className={cn("flex shrink-0", className)} data-group-mark="desk" data-group-bot={botGroup.bot ?? undefined}>{bot ? <BotFace bot={bot} size="line" className="size-(--size-icon-sm)" /> : <HideBotFace className="size-(--size-icon-sm)" />}</span>;
  return <BriefcaseBusinessIcon className={cn("size-(--size-icon-sm) shrink-0", className)} />;
}

/** The same mark as a menu entry draws it, for the group lists in menus. */
export function groupSymbol(group: Pick<AgentGroupSnapshot, "role">): MenuSymbol {
  return isBotGroup(group) ? "desk" : "group";
}
