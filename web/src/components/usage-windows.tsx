// An account's limit windows (its five hours, seven days or month, and a
// model's under them), as every surface that lists them draws them: the
// sidebar's Usage popover on one line each, Usage in Overview with the bar
// under it, and the phone's usage sheet, whose reset is a time of day.
import type { LimitCell, WindowReading } from "../generated/hided-ws";
import { useInterfaceTranslation } from "../i18n/client";
import { requireInterfaceLanguage } from "../i18n/locale";
import { cn } from "../lib/utils";
import { drawnWindows, percentLabel, resetCountdown, resetTime, usageTone, windowLabel, windowPercent, type UsageTone } from "../usage";
import type { UsageOutline } from "./usage-history";

export const USAGE_TEXT: Record<UsageTone, string> = { success: "text-success", warning: "text-warning", danger: "text-destructive", muted: "text-muted-foreground" };
const FILL_TONE: Record<UsageTone, string> = { success: "bg-success", warning: "bg-warning", danger: "bg-destructive", muted: "bg-muted-foreground" };

type Size = "full" | "compact" | "phone";

export function UsageWindows({ agent, cell, now, onOutline, size = "full" }: { agent: string; cell: LimitCell | undefined; now: number; onOutline?: (window: UsageOutline) => void; size?: Size }) {
  const { t, i18n } = useInterfaceTranslation();
  if (!cell || cell.state === "loading") return <span data-usage-value="true" className="text-caption text-muted-foreground">…</span>;
  if (cell.state !== "reading") return <div className="text-caption text-muted-foreground">
    <span data-usage-value="true">{t("common.unavailable")}</span>
    {cell.state === "unavailable" && cell.cause === "signed_out" ? <p>{t("usage.signedOut", { command: agent })}</p> : null}
    {cell.state === "unavailable" && cell.cause === "not_installed" ? <p>{t("usage.notInstalled", { command: agent })}</p> : null}
  </div>;
  const windows = drawnWindows(cell, now);
  // A model's window under its account window says its reset only where it
  // differs from the line above: the same reset twice only crowds the row.
  const words = (window: WindowReading) => window.outcome.state !== "open" ? null
    : size === "phone" ? t("mobile.usage.resets", { time: resetTime(requireInterfaceLanguage(i18n.language), window.outcome.resets_at_s * 1000, new Date(now)) })
    : resetCountdown(window.outcome.resets_at_s, now, t);
  const parentReset = new Map(windows.filter((window) => window.scope.kind !== "model").map((window) => [window.kind, words(window)]));
  return windows.map((window) => {
    const reset = words(window);
    const shown = window.scope.kind === "model" && reset === parentReset.get(window.kind) ? null : reset;
    return <UsageLine key={`${window.kind}-${window.scope.kind === "model" ? window.scope.label : "all"}`} window={window} reset={shown} now={now} onOutline={onOutline} size={size} />;
  });
}

function UsageLine({ window, reset, now, onOutline, size }: { window: WindowReading; reset: string | null; now: number; onOutline?: (window: UsageOutline) => void; size: Size }) {
  const { t } = useInterfaceTranslation();
  const percent = windowPercent(window, now);
  const bucket = window.scope.kind === "model";
  const compact = size === "compact";
  const phone = size === "phone";
  const bar = percent === null ? null : <div aria-hidden="true" className={cn("h-xs overflow-hidden rounded-full bg-border", compact && "ml-auto w-(--size-control-lg) shrink-0")}><div className={cn("h-full rounded-full", FILL_TONE[usageTone(percent)])} style={{ width: `${Math.min(Math.max(percent, 0), 100)}%` }} /></div>;
  const value = percent === null ? t("usage.notStarted") : phone ? t("mobile.usage.used", { percent: percentLabel(percent) }) : percentLabel(percent);
  return <div onMouseEnter={() => onOutline?.(window.kind === "monthly" ? null : window.kind)} onMouseLeave={() => onOutline?.(null)} className={cn("flex flex-col gap-xs", bucket && "pl-md")} data-usage-window-row={window.kind} data-usage-bucket={window.scope.kind === "model" ? window.scope.label : undefined}>
    <div className="flex items-baseline gap-xs">
      <span className={cn("min-w-0 truncate font-medium text-subtle-foreground", phone ? "text-body" : "text-caption")} title={window.scope.kind === "model" ? window.scope.label : undefined}>{window.scope.kind === "model" ? `└ ${window.scope.label}` : windowLabel(window.kind, t)}</span>
      {reset && !phone ? <span className="shrink-0 whitespace-nowrap font-mono text-micro text-muted-foreground" data-usage-reset="true">· {reset}</span> : null}
      {compact ? bar : null}
      <span className={cn("shrink-0 font-semibold", !(compact && percent !== null) && "ml-auto", phone ? "text-body tabular-nums" : "font-mono text-caption", USAGE_TEXT[usageTone(percent)])} data-usage-value="true">{value}</span>
    </div>
    {compact ? null : bar}
    {reset && phone ? <span className="text-caption text-muted-foreground" data-usage-reset="true">{reset}</span> : null}
  </div>;
}
