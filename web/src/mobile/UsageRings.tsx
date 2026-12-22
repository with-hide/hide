// How much of each agent's limit is used, at the head of the 에이전트 list, and
// the sheet the rings open: every account's windows and when each resets
// (docs/ui-behavior/phone-app.md). `usageModel.ts` says what is drawn;
// the windows are the desktop's own part (`UsageWindows`).
import { useRef, useState } from "react";
import { AgentMark } from "../AgentMark";
import { agentProductName } from "../agentAdapters";
import { formatAgo, useClockText, useMinuteClock } from "../components/elapsed";
import { GaugeRing } from "../components/gauge-ring";
import { Button } from "../components/ui/button";
import { Sheet, SheetContent, SheetTitle, SheetTrigger } from "../components/ui/sheet";
import { USAGE_TEXT, UsageWindows } from "../components/usage-windows";
import { useInterfaceTranslation } from "../i18n/translator";
import { requireInterfaceLanguage } from "../i18n/locale";
import { cn } from "../lib/utils";
import { percentLabel, usageTone, windowLabel } from "../usage";
import { headName, type PhoneUsage } from "./protocol";
import { usageRings, usageSheet, type UsageAgent } from "./usageModel";

/** A computer whose usage the head shows; its usage is absent until it came and from an older computer, which sends none. */
export type UsageComputer = { key: string; name: string; usage: PhoneUsage | null | undefined };

/** The rings as one press, which opens the sheet; nothing while no agent has one. `grouped` (모든 기기) heads each computer's agents with its name. */
export function UsageRings({ computers, grouped }: { computers: readonly UsageComputer[]; grouped: boolean }) {
  const { t } = useInterfaceTranslation();
  const now = useMinuteClock();
  const [open, setOpen] = useState(false);
  const trigger = useRef<HTMLButtonElement>(null);
  const told = computers.flatMap(({ usage, ...computer }) => (usage ? [{ ...computer, usage }] : []));
  const rings = usageRings(told.map(({ usage }) => usage), now);
  // The sheet outlives its rings while it has a line left; the last window to reset while it is read closes it.
  const read = told.map((computer) => ({ ...computer, ...usageSheet(computer.usage, now) })).filter(({ agents }) => agents.length > 0);
  if (open && read.length === 0) setOpen(false);
  if (read.length === 0 || (rings.length === 0 && !open)) return null;
  const spoken = rings.map((ring) => t("mobile.usage.ring", { agent: agentProductName(ring.agent), window: windowLabel(ring.window, t), percent: percentLabel(ring.percent) }));
  return (
    <Sheet open={open} onOpenChange={setOpen}>
      <SheetTrigger asChild>
        <Button ref={trigger} variant="ghost" aria-label={[t("usage.title"), ...spoken].join(", ")} className="-ml-md h-(--size-touch-target) min-w-(--size-touch-target) shrink-0 gap-none px-none" data-phone-usage="true">
          {rings.map((ring) => {
            const tone = usageTone(ring.percent);
            return (
              <span key={ring.agent} aria-hidden="true" className={cn("relative flex size-(--size-control) shrink-0 items-center justify-center", USAGE_TEXT[tone])} data-phone-usage-ring={ring.agent} data-phone-usage-tone={tone}>
                <GaugeRing percent={ring.percent} track="stroke-border" className="absolute inset-0 size-full" />
                <AgentMark kind={ring.agent} className="size-(--size-agent-mark)" />
              </span>
            );
          })}
        </Button>
      </SheetTrigger>
      <SheetContent side="bottom" returnFocusTo={() => trigger.current} aria-describedby={undefined} className="phone-safe-bottom phone-sheet-list rounded-t-xl" data-phone-usage-sheet="true">
        <SheetTitle className="px-xl pt-xl text-headline">{t("usage.title")}</SheetTitle>
        <div className="flex min-h-0 flex-col overflow-y-auto px-xl pb-xl">
          {read.map((computer) => <ComputerUsage key={computer.key} name={computer.name} agents={computer.agents} readAt={computer.readAt} now={now} grouped={grouped} />)}
        </div>
      </SheetContent>
    </Sheet>
  );
}

/** How long ago a reading was made, counted on the window's clock. */
function useReadAgo(at: number | null): string | null {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  return useClockText((now) => (at === null ? null : formatAgo(language, t, at, now)));
}

/** One computer's agents under its name and how long ago they were read. */
function ComputerUsage({ name, agents, readAt, now, grouped }: { name: string; agents: UsageAgent[]; readAt: number | null; now: number; grouped: boolean }) {
  const ago = useReadAgo(readAt);
  return (
    <section className={cn("flex flex-col", grouped && "pt-lg")} data-phone-usage-computer={name}>
      <p className={cn("flex min-w-0 items-baseline gap-xs pt-xs pb-md", grouped ? "text-subhead" : "text-body")}>
        <span className={cn("min-w-0 truncate", grouped ? "font-semibold text-foreground" : "text-muted-foreground")}>{headName(name)}</span>
        {ago ? <span className="shrink-0 text-body text-muted-foreground" data-phone-usage-read="true">· {ago}</span> : null}
      </p>
      {agents.map((agent) => <AgentUsageRows key={agent.agent} agent={agent} now={now} />)}
    </section>
  );
}

/** One agent: its default account's windows, and each other account's under its profile's name; the default is named only beside another. */
function AgentUsageRows({ agent, now }: { agent: UsageAgent; now: number }) {
  const { t } = useInterfaceTranslation();
  const named = agent.accounts.some((account) => account.name !== null);
  return (
    <div className="flex flex-col gap-lg border-t border-border py-lg" data-phone-usage-agent={agent.agent}>
      <h3 className="flex items-center gap-sm text-subhead font-semibold text-foreground"><AgentMark kind={agent.agent} />{agent.label}</h3>
      {agent.accounts.map((account) => (
        <div key={account.name ?? ""} className="flex flex-col gap-md" data-phone-usage-account={account.name ?? ""}>
          {named || account.staleSince !== null ? (
            <div className="flex min-w-0 flex-col gap-xxs">
              {named ? <h4 className="truncate text-body font-semibold text-foreground">{account.name ?? t("agentProfiles.builtIn")}</h4> : null}
              {account.staleSince !== null ? <StaleLine since={account.staleSince} /> : null}
            </div>
          ) : null}
          <UsageWindows agent={agent.agent} cell={account.limits} now={now} size="phone" />
        </div>
      ))}
    </div>
  );
}

function StaleLine({ since }: { since: number }) {
  const { t } = useInterfaceTranslation();
  const ago = useReadAgo(since) ?? "";
  return <p className="text-caption text-muted-foreground" data-phone-usage-stale="true">{t("mobile.usage.stale", { ago })}</p>;
}
