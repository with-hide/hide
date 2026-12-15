import { useInterfaceTranslation } from "../../i18n/client";
import { formatDateTime } from "../../i18n/format";
import { requireInterfaceLanguage } from "../../i18n/locale";
import { sameDay } from "../../deskThreads";
import { cn } from "../../lib/utils";
import { RuleLine } from "../conversation/rule-line";

const DAY_MS = 24 * 60 * 60 * 1000;

/** One day's caption over its first message, the newest days `오늘` and `어제` (Doop FeedDivider): words and a line, no box. */
export function DayCaption({ at, className }: { at: number; className?: string }) {
  const { t, i18n } = useInterfaceTranslation();
  const now = Date.now();
  return (
    <RuleLine align="start" className={cn("py-sm", className)} data-desk-thread-day="true">
      {sameDay(at, now) ? t("desk.list.today") : sameDay(at, now - DAY_MS) ? t("desk.talk.yesterday") : formatDateTime(requireInterfaceLanguage(i18n.language), at, { month: "long", day: "numeric" })}
    </RuleLine>
  );
}
