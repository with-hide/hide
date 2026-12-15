import { useInterfaceTranslation } from "../../i18n/client";
import { formatDateTime } from "../../i18n/format";
import { requireInterfaceLanguage } from "../../i18n/locale";
import { sameDay } from "../../deskThreads";
import { cn } from "../../lib/utils";
import { RuleLine } from "../conversation/rule-line";

const DAY_MS = 24 * 60 * 60 * 1000;

/** A day in words: `오늘`, `어제`, else its date (`12월 12일`). */
export function useDayWords(): (at: number) => string {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  const now = Date.now();
  return (at) => (sameDay(at, now) ? t("desk.list.today") : sameDay(at, now - DAY_MS) ? t("desk.talk.yesterday") : formatDateTime(language, at, { month: "long", day: "numeric" }));
}

/** One day's caption over its first message, the newest days `오늘` and `어제` (Doop FeedDivider): words and a line, no box. */
export function DayCaption({ at, className }: { at: number; className?: string }) {
  const day = useDayWords();
  return (
    <RuleLine align="start" className={cn("py-sm", className)} data-desk-thread-day="true">
      {day(at)}
    </RuleLine>
  );
}
