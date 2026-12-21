// Account windows at the sidebar foot. The core owns reads and preferences;
// this view formats typed outcomes and sends visibility hints.
import { memo, useEffect, useRef, useState } from "react";
import { ChartNoAxesCombinedIcon, SettingsIcon } from "lucide-react";
import type { Actions } from "../actions";
import { AgentMark } from "../AgentMark";
import { AGENT_ADAPTERS, agentProductName } from "../agentAdapters";
import type { AgentUsage, UsagePreferences } from "../generated/hided-ws";
import { useInterfaceTranslation } from "../i18n/client";
import { cn } from "../lib/utils";
import { useShellStore } from "../store";
import { hasLimits, percentLabel, SHORT_WINDOW, usageChips, usageTone, windowLabel } from "../usage";
import { UsageHistory, type UsageOutline } from "./usage-history";
import { USAGE_TEXT, UsageWindows } from "./usage-windows";
import { Button } from "./ui/button";
import { Hint } from "./ui/tooltip";
import { Popover, PopoverAnchor, PopoverContent, PopoverTrigger } from "./ui/popover";

const NO_ROWS: AgentUsage[] = [];
const NO_PREFS: UsagePreferences = { pinned: [], hidden: [] };

export function useUsageWindowHint(actions: Actions) {
  const live = useShellStore((s) => s.connection === "live");
  useEffect(() => {
    if (!live) return;
    const report = () => actions.observeUsage({ usage_window_visible: document.visibilityState === "visible" });
    report();
    document.addEventListener("visibilitychange", report);
    return () => document.removeEventListener("visibilitychange", report);
  }, [actions, live]);
}

export const Usage = memo(function Usage({ actions }: { actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const rows = useShellStore((s) => s.usage?.nodes[0]?.agents ?? NO_ROWS);
  const prefs = useShellStore((s) => s.rest?.ui_state?.usage ?? NO_PREFS);
  const node = useShellStore((s) => s.usage?.nodes[0]);
  const [outline, setOutline] = useState<UsageOutline>(null);
  const [open, setOpen] = useState(false);
  // An action that opens another layer runs once the popover has closed: while it is still open, Overview refuses to open over it.
  const afterClose = useRef<(() => void) | null>(null);
  // No closed-popover minute clock. Core snapshots expire chip readings.
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!open) return;
    actions.observeUsage({ usage_popover_open: true });
    const timer = window.setInterval(() => setNow(Date.now()), 60_000);
    return () => { window.clearInterval(timer); actions.observeUsage({ usage_popover_open: false }); };
  }, [actions, open]);
  const chips = usageChips(rows, prefs, now);
  const visible = AGENT_ADAPTERS.filter((adapter) => hasLimits(adapter) && !prefs.hidden.includes(adapter.agent_cli));
  if (!chips.length && !node?.history) return null;
  return <Popover open={open} onOpenChange={(next) => { setNow(Date.now()); setOpen(next); }}>
    <PopoverAnchor asChild><div className="flex min-w-0 flex-wrap gap-xs" data-usage-chips="true">
      {!chips.length ? <PopoverTrigger aria-label={t("usage.title")} data-usage-trigger="true" className="rounded-sm p-xs text-muted-foreground hover:bg-accent"><ChartNoAxesCombinedIcon className="size-(--size-icon)" /></PopoverTrigger> : null}
      {chips.map((chip) => {
        const label = agentProductName(chip.agent);
        const value = chip.percent !== null ? percentLabel(chip.percent) : chip.state === "loading" ? "…" : !chip.window || chip.state === "unreadable" ? t("common.unavailable") : t(chip.state === "not_started" ? "usage.notStarted" : "usage.expired");
        return <PopoverTrigger key={`${chip.agent}-${chip.window ?? "none"}`} data-usage-trigger="true" data-usage-chip={chip.agent} data-usage-window={chip.window} data-usage-state={chip.state}
          aria-label={[label, chip.window ? windowLabel(chip.window, t) : "", value].filter(Boolean).join(", ")}
          className={cn("flex h-(--size-control-sm) shrink-0 items-center gap-xxs rounded-sm bg-secondary px-xs font-mono text-micro font-semibold outline-none hover:fill-hovered focus-visible:ring-1 focus-visible:ring-ring data-[state=open]:fill-hovered", USAGE_TEXT[usageTone(chip.percent)])}>
          <AgentMark kind={chip.agent} className={chip.percent === null ? "opacity-(--opacity-dimmed) grayscale" : ""} />
          {chip.named && chip.window ? <span className="text-muted-foreground">{SHORT_WINDOW[chip.window]}</span> : null}
          {chip.percent !== null ? <span>{percentLabel(chip.percent)}</span> : null}
        </PopoverTrigger>;
      })}
    </div></PopoverAnchor>
    <PopoverContent side="top" align="start" className="flex w-(--size-usage-popover) flex-col gap-sm p-lg" data-usage-popover="true"
      onCloseAutoFocus={(event) => {
        const action = afterClose.current;
        afterClose.current = null;
        if (!action) return;
        event.preventDefault();
        action();
      }}>
      <div className="flex flex-wrap items-center gap-sm">
        <span className="min-w-0 flex-1 text-subhead font-semibold">{t("usage.title")}</span>
        <Hint label={t("usage.chooseChips")}><Button variant="ghost" size="icon-sm" onClick={() => { setOpen(false); actions.openSettings("usage"); }}><SettingsIcon /></Button></Hint>
      </div>
      {node ? <UsageHistory node={node} surface="popover" outline={outline} onHistory={() => { afterClose.current = () => actions.openUsageHistory(); setOpen(false); }}>
        <div className="usage-limits flex flex-col gap-md">
        {visible.map((adapter) => <div key={adapter.id} className="flex flex-col gap-xs" data-usage-row={adapter.agent_cli}>
        <div className="flex items-center gap-xs text-caption font-semibold"><AgentMark kind={adapter.agent_cli} />{adapter.label}</div>
        <UsageWindows agent={adapter.agent_cli} cell={rows.find((row) => row.agent === adapter.agent_cli)?.limits} now={now} onOutline={setOutline} size="compact" />
      </div>)}
        </div>
      </UsageHistory> : null}
    </PopoverContent>
  </Popover>;
});
