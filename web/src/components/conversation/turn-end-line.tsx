// Where a turn was cut short (operator 2026-12-06, the mockup's `차례 끝 줄`): one gray divider, its caption first and
// the rule after it, `중단됨 · 1초 일함 ›` for the operator's stop and `차례 끊김 · 사용 한도 · 4분 일함 ›` for a refusal,
// the reason in the warning colour. Its words are a session's end's (`useEndParts`), so a stop reads `중단됨` wherever
// it is drawn. A session beside Desk, a pane's conversation mode, a Hide Bot thread and the phone draw it through this
// part; pressed, it unfolds the turn's steps under it (`children`), and with nothing to unfold it is no button.

import { ChevronDownIcon, ChevronRightIcon } from "lucide-react";
import type { ReactNode } from "react";
import type { TurnEndReason } from "../../desk";
import { requireInterfaceLanguage } from "../../i18n/locale";
import { useInterfaceTranslation } from "../../i18n/translator";
import { formatElapsed } from "../elapsed";
import { Button } from "../ui/button";
import { RuleLine } from "./rule-line";
import { useEndParts } from "./session-end-line";

/**
 * `workedMs` is how long the turn ran, from its message to its end, where both are known; `onToggle` unfolds the turn's
 * steps, given as `children` while `open`, and is left out when the turn holds none (or the screen opens none).
 */
export function TurnEndLine({ reason, workedMs, open = false, onToggle, children }: { reason: TurnEndReason; workedMs: number | null; open?: boolean; onToggle?: () => void; children?: ReactNode }) {
  const { t, i18n } = useInterfaceTranslation();
  const { word, why } = useEndParts({ stopped: true, reason });
  const worked = workedMs === null ? null : t("conversation.end.worked", { time: formatElapsed(requireInterfaceLanguage(i18n.language), workedMs) });
  const Chevron = open ? ChevronDownIcon : ChevronRightIcon;
  const caption = (
    <>
      <span className="min-w-0 truncate">
        <span className="font-medium text-subtle-foreground">{word}</span>
        {why === null ? null : <> · <span className="text-warning">{why}</span></>}
        {worked === null ? null : ` · ${worked}`}
      </span>
      {onToggle ? <Chevron aria-hidden="true" className="size-(--size-icon-sm)" /> : null}
    </>
  );
  return (
    <div className="flex min-w-0 flex-col gap-xs" data-conversation-turn-end={reason}>
      <RuleLine align="start">
        {onToggle ? (
          <Button variant="text" size="inline" className="gap-xxs text-muted-foreground hover:text-foreground" aria-expanded={open} onClick={onToggle}>
            {caption}
          </Button>
        ) : (
          caption
        )}
      </RuleLine>
      {open && children ? (
        <div className="flex min-w-0 flex-col gap-xs border-l border-border pl-md" aria-label={t("conversation.end.steps")} data-conversation-turn-steps="true">
          {children}
        </div>
      ) : null}
    </div>
  );
}
