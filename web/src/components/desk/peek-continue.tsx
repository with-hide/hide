// The line over a Hide & Peek conversation opened in Hide's window (Doop frame f0bka31-3n): where it came from and when it
// last moved, and `작은 창에서 이어가기`, which hands it to the small window while Hide & Peek is on in this app.

import { useAskHotkey } from "../../askHotkey";
import { hostBridge } from "../../host";
import { useInterfaceTranslation } from "../../i18n/client";
import { requireInterfaceLanguage } from "../../i18n/locale";
import { agoText } from "../../externalTools";
import type { DeskThreadRow } from "../../snapshot";
import { HideBotFace } from "../bot-mark";
import { useMinuteClock } from "../elapsed";
import { Button } from "../ui/button";

export function PeekContinueLine({ row }: { row: Pick<DeskThreadRow, "number" | "last_at_unix_ms"> }) {
  const { t, i18n } = useInterfaceTranslation();
  const now = useMinuteClock();
  const status = useAskHotkey();
  const continueIn = hostBridge()?.askHotkey?.continueIn;
  return (
    <div className="flex min-w-0 items-center gap-sm px-md pt-sm text-caption text-muted-foreground" data-desk-peek-line={row.number}>
      <span className="min-w-0 flex-1 truncate">
        {t("ask.source.hotkey")} · {agoText(row.last_at_unix_ms, now, t, requireInterfaceLanguage(i18n.language))}
      </span>
      {status?.on && continueIn ? (
        <Button variant="outline" size="sm" className="shrink-0 gap-xs" onClick={() => continueIn(row.number)} data-desk-peek-continue={row.number}>
          <HideBotFace className="size-(--size-icon) rounded-xs" />
          {t("ask.continueSmall")}
        </Button>
      ) : null}
    </div>
  );
}
