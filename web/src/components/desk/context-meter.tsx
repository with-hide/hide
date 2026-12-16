import type { ComponentProps } from "react";
import { useInterfaceTranslation } from "../../i18n/client";
import { formatPercent } from "../../i18n/format";
import { requireInterfaceLanguage, type InterfaceLanguage } from "../../i18n/locale";
import { cn } from "../../lib/utils";
import type { DeskContextUsage } from "../../snapshot";
import { compactTokens } from "../../usageHistory";
import { Hint } from "../ui/tooltip";

/** From this share of the window on, the ring and its percent take the warning colour: the session is near the point where its agent compacts or stops. */
export const CONTEXT_WARN_PERCENT = 80;

const CENTER = 8;
const RADIUS = 6;
const STROKE = 2;

/** The share of its window a session's context fills, in whole percent, at most 100 (an agent may report more than its window while it compacts). */
export function contextPercent(usage: DeskContextUsage): number {
  return Math.min(100, Math.round((usage.used / usage.size) * 100));
}

/**
 * How full the session's context is, as its box draws it: always for a thread; for a bot's lasting conversation, which
 * never starts over, only from the share its agent is near to shortening it at (contract, Q-8).
 */
export function contextShown<U extends DeskContextUsage>(usage: U | null, lasting: boolean): U | null {
  return usage && lasting && contextPercent(usage) < CONTEXT_WARN_PERCENT ? null : usage;
}

/**
 * How full a Hide Bot thread's session context is, left of its reply box's send or stop (operator decision 2026-12-05,
 * option A1): a ring filled by the share and the share in percent, warning colour from `CONTEXT_WARN_PERCENT`; the
 * amounts (`컨텍스트 45.2K / 1M 토큰`) are its hover and its accessible name. A caller draws none while the share is
 * unknown.
 */
export function ContextMeter({ usage }: { usage: DeskContextUsage }) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  const label = contextLabel(usage, language, t);
  return (
    <Hint label={label}>
      <ContextMark usage={usage} label={label} language={language} />
    </Hint>
  );
}

/** The meter on the phone, which has no hover: the same ring and percent, the amounts its accessible name alone. */
export function PhoneContextMeter({ usage }: { usage: DeskContextUsage }) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  return <ContextMark usage={usage} label={contextLabel(usage, language, t)} language={language} />;
}

type T = ReturnType<typeof useInterfaceTranslation>["t"];

function contextLabel(usage: DeskContextUsage, language: InterfaceLanguage, t: T): string {
  return t("desk.composer.context", { used: compactTokens(usage.used, language), size: compactTokens(usage.size, language) });
}

function ContextMark({ usage, label, language, ...trigger }: { usage: DeskContextUsage; label: string; language: InterfaceLanguage } & ComponentProps<"span">) {
  const percent = contextPercent(usage);
  const warn = percent >= CONTEXT_WARN_PERCENT;
  return (
    <span {...trigger} role="img" aria-label={label} className={cn("inline-flex shrink-0 items-center gap-xxs px-xxs text-caption tabular-nums", warn ? "text-warning" : "text-muted-foreground")} data-desk-context={warn ? "warn" : "rest"}>
      <svg viewBox={`0 0 ${CENTER * 2} ${CENTER * 2}`} className="size-(--size-icon) -rotate-90" aria-hidden="true">
        <circle cx={CENTER} cy={CENTER} r={RADIUS} fill="none" strokeWidth={STROKE} className="stroke-current opacity-(--opacity-quiet-mark)" />
        <circle cx={CENTER} cy={CENTER} r={RADIUS} fill="none" strokeWidth={STROKE} pathLength={100} strokeDasharray={`${percent} 100`} className="stroke-current" data-desk-context-fill={percent} />
      </svg>
      {formatPercent(language, percent)}
    </span>
  );
}
