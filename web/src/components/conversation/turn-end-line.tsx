// Where a turn was cut short (operator 2026-12-06, the mockup's `차례 끝 줄`): one gray divider, its caption first and
// the rule after it, `중단됨 · 1초 일함` for the operator's stop and `차례 끊김 · 사용 한도 · 4분 일함` for a refusal,
// the reason in the warning colour. Its words are a session's end's (`useEndParts`), so a stop reads `중단됨` wherever
// it is drawn. A session beside Desk, a pane's conversation mode, a Hide Bot thread and the phone draw it through this
// part. It opens nothing: the turn's steps open from its one line above it (`TrailLine`) or its one run's.

import type { TurnEndReason } from "../../desk";
import { requireInterfaceLanguage } from "../../i18n/locale";
import { useInterfaceTranslation } from "../../i18n/translator";
import { formatElapsed } from "../elapsed";
import { RuleLine } from "./rule-line";
import { useEndParts } from "./session-end-line";

/** `workedMs` is how long the turn ran, from its message to its end, where both are known. */
export function TurnEndLine({ reason, workedMs }: { reason: TurnEndReason; workedMs: number | null }) {
  const { t, i18n } = useInterfaceTranslation();
  const { word, why } = useEndParts({ stopped: true, reason });
  const worked = workedMs === null ? null : t("conversation.end.worked", { time: formatElapsed(requireInterfaceLanguage(i18n.language), workedMs) });
  return (
    <div className="flex min-w-0 flex-col gap-xs" data-conversation-turn-end={reason}>
      <RuleLine align="start">
        <span className="min-w-0 truncate">
          <span className="font-medium text-subtle-foreground">{word}</span>
          {why === null ? null : <> · <span className="text-warning">{why}</span></>}
          {worked === null ? null : ` · ${worked}`}
        </span>
      </RuleLine>
    </div>
  );
}
