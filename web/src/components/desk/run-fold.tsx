// An automation's runs in its one thread (round-3, S5, S13; Doop parts DayRule and RunFold; 정한 것 6, 14, 30): each run
// stands as the day it ran, the quiet runs next to each other fold into one line a press opens, and under a run that could
// not check, that is done, or that ended without reporting, one line says so. What each line is comes from `runShow`
// (`autoCard.ts`); these draw it, on the phone too.

import { CheckIcon, ChevronDownIcon, ChevronRightIcon, EyeOffIcon } from "lucide-react";
import { useState } from "react";
import type { RunFoot, RunHead } from "../../autoCard";
import { sameDay } from "../../deskThreads";
import { useInterfaceTranslation } from "../../i18n/client";
import { requireInterfaceLanguage } from "../../i18n/locale";
import { cn } from "../../lib/utils";
import { RuleLine } from "../conversation/rule-line";
import { RowButton } from "../ui/row-button";

/** `12-19 (토)`: a run's day as its thread's line names it, in this computer's time. */
function dayWords(at: number, language: string): string {
  const when = new Date(at);
  const weekday = new Intl.DateTimeFormat(language, { weekday: "short" }).format(when);
  return `${String(when.getMonth() + 1).padStart(2, "0")}-${String(when.getDate()).padStart(2, "0")} (${weekday})`;
}

/** `09:01`, in this computer's time. */
function clockWords(at: number): string {
  const when = new Date(at);
  return `${String(when.getHours()).padStart(2, "0")}:${String(when.getMinutes()).padStart(2, "0")}`;
}

/** A run's message as its thread draws it: the day it ran (the first run's time with it), or the quiet runs folded into one line. */
export function RunHeadLine({ head, size = "desktop" }: { head: RunHead; size?: "desktop" | "phone" }) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  const [open, setOpen] = useState(false);
  if (head.kind === "day") {
    return (
      <RuleLine align="center" className="px-lg py-sm" data-auto-run-day={head.first ? "first" : "day"}>
        {dayWords(head.at, language)}{head.first ? ` · ${t("autoCard.run.first", { time: clockWords(head.at) })}` : null}
      </RuleLine>
    );
  }
  const runs = head.runs;
  const from = runs[0]!.at;
  const to = runs.at(-1)!.at;
  const oneDay = sameDay(from, to);
  const note = runs.at(-1)!.note;
  // A day's runs fold under no day line of their own, by their times (정한 것 6); runs over days under the days' span.
  const said = runs.length === 1 ? t("autoCard.run.quiet") : t("autoCard.run.quietCount", { count: runs.length });
  const span = oneDay && runs.length > 1 ? `${clockWords(from)} ~ ${clockWords(to)} · ` : "";
  const Chevron = open ? ChevronDownIcon : ChevronRightIcon;
  return (
    <div className="flex min-w-0 flex-col" data-auto-run-quiet={runs.length}>
      {oneDay && runs.length > 1 ? null : (
        <RuleLine align="center" className="px-lg py-sm">{oneDay ? dayWords(from, language) : `${dayWords(from, language)} ~ ${dayWords(to, language)}`}</RuleLine>
      )}
      <RowButton className={cn("gap-xs px-lg text-muted-foreground", size === "phone" ? "min-h-(--size-touch-target) text-body" : "text-caption")} aria-expanded={open} onClick={() => setOpen(!open)} data-auto-run-quiet-toggle="true">
        <Chevron aria-hidden="true" className="size-(--size-icon-sm) shrink-0" />
        <span className="min-w-0 truncate">{span}{said}{note ? ` · ${note}` : ""}</span>
      </RowButton>
      {open ? (
        <ol className={cn("flex min-w-0 flex-col gap-xxs pl-xl pr-lg pb-xs text-muted-foreground", size === "phone" ? "text-body" : "text-caption")} data-auto-run-quiet-list="true">
          {runs.map((run, index) => <li key={`${run.at}-${index}`} className="min-w-0 truncate">{oneDay ? clockWords(run.at) : `${dayWords(run.at, language)} ${clockWords(run.at)}`} · {t("autoCard.run.quiet")}{run.note ? ` · ${run.note}` : ""}</li>)}
        </ol>
      ) : null}
    </div>
  );
}

/** One line under a run that could not check (warning, never folded), that is done, or that ended without reporting. */
export function RunFootLine({ foot, size = "desktop" }: { foot: RunFoot; size?: "desktop" | "phone" }) {
  const { t } = useInterfaceTranslation();
  const Icon = foot.kind === "miss" ? EyeOffIcon : CheckIcon;
  const words = foot.kind === "miss" ? t("autoCard.run.miss") : foot.kind === "done" ? t("autoCard.run.done") : t("autoCard.run.unreported");
  return (
    <p className={cn("flex min-w-0 items-center gap-xs pt-xs", size === "phone" ? "text-body" : "text-caption", foot.kind === "miss" ? "text-warning" : "text-muted-foreground")} data-auto-run-foot={foot.kind}>
      {foot.kind === "unreported" ? null : <Icon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" />}
      <span className="min-w-0 truncate">{words}{foot.note ? ` · ${foot.note}` : ""}</span>
    </p>
  );
}
