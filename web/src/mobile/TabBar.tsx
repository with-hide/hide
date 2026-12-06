// The phone's bottom bar (PRD mobile-companion-ui B28; mission-131, operator decision 2026-12-06): 알림, 에이전트, 미션 and PR,
// each with its icon and its name. 알림 holds what waits on the operator, 내 차례 and 읽을 것, and alone carries a number, 내
// 차례's. The bots lead the 에이전트 tab as its bot section, as the desktop sidebar's bots stand above its task list, so the bar
// keeps its four places whether or not Hide Bot is on. The bar is drawn on the lists only, never over a page, and Settings opens
// from the button at the top of each list (`SettingsButton`).

import { BellIcon, GitPullRequestIcon, ListIcon, Settings2Icon, WaypointsIcon } from "lucide-react";
import type { ComponentType } from "react";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import type { MessageKey } from "../i18n/catalogs";
import { useInterfaceTranslation } from "../i18n/translator";
import { attentionBadge, openSettings, setTab, useOwnLines, usePhone, type PhoneTab } from "./store";

export const PHONE_TABS: readonly { id: PhoneTab; icon: ComponentType<{ className?: string; "aria-hidden"?: "true" }>; label: MessageKey }[] = [
  { id: "attention", icon: BellIcon, label: "mobile.tab.attention" },
  { id: "agents", icon: ListIcon, label: "mobile.tab.agents" },
  { id: "missions", icon: WaypointsIcon, label: "mobile.tab.missions" },
  { id: "prs", icon: GitPullRequestIcon, label: "mobile.tab.prs" },
];

/**
 * The 알림 tab's number, the 내 차례 count of the list shown: in 모든 기기 every computer's together, as that list draws them
 * (`gatheredNeedsYou`); else the open computer's, its rows and the own lines its core puts there (an automation stopped for a
 * person, PRD automations D-12, B23; a mission's own item; a Hide Bot thread that asks, PRD Hide Bot 2 B37, B40), the number the
 * desktop's 내 차례 says. No other place carries one (mission-131: a bot tile's dot and a mission row's mark say theirs).
 */
function useAttentionCount(): number {
  const here = attentionBadge(usePhone((s) => s.groups), useOwnLines());
  return usePhone((s) => s.gatheredNeedsYou) ?? here;
}

/** The top of each list's way to Settings, which has no place on the bottom bar (PRD Hide Bot 2 B35, D-32). */
export function SettingsButton() {
  const { t } = useInterfaceTranslation();
  return (
    <Button variant="ghost" size="icon" aria-label={t("mobile.settings.title")} data-phone-settings-open="true" className="-mr-sm size-(--size-touch-target) text-foreground" onClick={openSettings}>
      <Settings2Icon aria-hidden="true" className="size-(--size-icon-lg)" />
    </Button>
  );
}

export function TabBar({ active }: { active: PhoneTab }) {
  return <TabBarView active={active} attention={useAttentionCount()} onTab={setTab} />;
}

/** The bar drawn from its values: the tab shown, the 알림 number and what a press does, for a scene that shows the phone (What's new). */
export function TabBarView({ active, attention, onTab }: { active: PhoneTab; attention: number; onTab: (tab: PhoneTab) => void }) {
  const { t } = useInterfaceTranslation();
  return (
    <nav aria-label={t("mobile.tabs")} className="phone-safe-bottom sticky bottom-0 mt-auto grid grid-flow-col auto-cols-fr border-t border-border bg-background" data-phone-tabs={active}>
      {PHONE_TABS.map(({ id, icon: Icon, label }) => {
        const count = id === "attention" ? attention : 0;
        const here = id === active;
        return (
          <Button
            key={id}
            variant="ghost"
            aria-current={here ? "page" : undefined}
            aria-label={count > 0 ? `${t(label)} ${count}` : t(label)}
            data-phone-tab={id}
            data-phone-tab-count={count > 0 ? String(count) : undefined}
            className={`h-auto min-h-(--size-touch-target) min-w-0 flex-col gap-xxs rounded-none px-xxs py-sm text-caption ${here ? "text-foreground" : "text-muted-foreground"}`}
            onClick={() => onTab(id)}
          >
            <span className="relative">
              <Icon aria-hidden="true" className="size-(--size-icon-lg)" />
              {count > 0 ? (
                <Badge aria-hidden="true" className="absolute -right-md -top-xs min-w-(--size-badge-height) rounded-full bg-mission-hold px-xs font-mono text-background">{count}</Badge>
              ) : null}
            </span>
            {/* Four places share a phone's width; a long word at a large text size ends in an ellipsis rather than meeting the next. */}
            <span className="max-w-full truncate">{t(label)}</span>
          </Button>
        );
      })}
    </nav>
  );
}
