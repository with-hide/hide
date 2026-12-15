import { useInterfaceTranslation } from "../i18n/client";
import { requireInterfaceLanguage } from "../i18n/locale";
import { usd } from "../projectStatus";
import { Hint } from "./ui/tooltip";

// The parts a `최근 7일` is drawn from, a project's (ProjectTool, PRD
// project-panel-results B21-B25) and a bot's (`desk/bot-week.tsx`,
// mission-134): one figure, the week's bars and a list of amounts, so both
// weeks read alike and one rule changes both.

/**
 * A 최근 7일 figure: its value and note, or, with nothing yet, what fills it,
 * dimmed (B21). The dimming is the words' colour, never the card's opacity:
 * a translucent card lets its background show through unevenly at its edges.
 */
export function Figure({ label, kind, ...shown }: { label: string; kind: string } & ({ value: string; note: string | null } | { empty: string })) {
  if ("empty" in shown) {
    return (
      <span className="flex min-w-0 flex-col rounded-sm bg-card px-sm py-xs" data-week-figure={kind} data-week-figure-empty="true">
        <span className="truncate text-micro text-subtle-foreground">{label}</span>
        <span className="truncate py-xxs text-caption text-subtle-foreground">{shown.empty}</span>
      </span>
    );
  }
  return (
    <span className="flex min-w-0 flex-col rounded-sm bg-card px-sm py-xs" data-week-figure={kind}>
      <span className="truncate text-micro text-muted-foreground">{label}</span>
      <span className="truncate text-subhead font-semibold tabular-nums text-foreground">{shown.value}</span>
      {shown.note ? <span className="truncate text-micro text-muted-foreground">{shown.note}</span> : null}
    </span>
  );
}

/**
 * The week's bars, oldest first with today last (B21): a bar's height is its
 * day's cost against the week's largest, a dot over it says something merged
 * that day where `merged` counts merges, and hovered or focused it names the
 * day and its cost, and its merges where they are counted.
 */
export function DayBars({ days, heights, merged = null }: { days: readonly { date: string; micro_usd: number }[]; heights: readonly number[]; merged?: readonly number[] | null }) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  const names = days.map((day, index) => (index === days.length - 1 ? t("projectTool.week.today") : weekdayWords(language, day.date)));
  return (
    <div className="flex min-w-0 flex-col gap-xxs" data-week-days={days.length}>
      <span className="flex h-(--size-control-sm) items-end gap-px">
        {days.map((day, index) => {
          const height = heights[index] ?? 0;
          const count = merged?.[index] ?? 0;
          const cost = usd(day.micro_usd, language);
          const label = merged ? t("projectTool.week.dayHint", { day: names[index]!, cost, count }) : t("projectTool.week.dayCost", { day: names[index]!, cost });
          return (
            <Hint key={day.date} label={label} side="bottom">
              <span role="img" tabIndex={0} className="flex h-full min-w-0 flex-1 flex-col items-center justify-end gap-px rounded-xs outline-none focus-visible:ring-1 focus-visible:ring-inset focus-visible:ring-ring" data-cost-day={day.date} data-day-merged={merged ? count : undefined}>
                {count > 0 ? <span className="size-(--lens-bar-height) shrink-0 rounded-full bg-pr-merged" data-day-merge-dot="true" /> : null}
                <span className="w-full shrink-0 rounded-t-xs bg-primary" style={barStyle(height)} />
              </span>
            </Hint>
          );
        })}
      </span>
      <span aria-hidden="true" className="flex gap-px text-micro text-subtle-foreground">
        {names.map((name, index) => <span key={days[index]!.date} className="min-w-0 flex-1 truncate text-center">{name}</span>)}
      </span>
    </div>
  );
}

/** A day bar's height and tone: its share of the bar's room, a day with none a quiet stub. */
export function barStyle(height: number): { height: string; opacity: number } {
  return { height: `${Math.max(height * 80, height > 0 ? 8 : 2)}%`, opacity: height > 0 ? 1 : 0.3 };
}

/** A day's short weekday name, read as the calendar date it is (`금`). */
export function weekdayWords(language: string, date: string): string {
  return new Intl.DateTimeFormat(language, { weekday: "short", timeZone: "UTC" }).format(new Date(`${date}T00:00:00Z`));
}

/** A titled list of amounts, each a name, a muted note and its money, and how many more the list leaves out; nothing when there is no row. */
export function AmountList({ title, rows, kind, more = 0 }: { title: string; rows: { key: string; name: string; note: string | null; microUsd: number }[]; kind: string; more?: number }) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  if (rows.length === 0) return <span />;
  return (
    <section className="min-w-0 space-y-xs">
      <h3 className="font-medium text-subtle-foreground">{title}</h3>
      <ul className="flex flex-col" data-cost-amounts={kind}>
        {rows.map((row) => (
          <li key={row.key} className="flex min-w-0 items-center gap-sm border-b border-border py-xs">
            <span className="min-w-0 flex-1 truncate" title={row.note ? `${row.name} · ${row.note}` : row.name}><span className="text-foreground">{row.name}</span>{row.note ? <span className="text-muted-foreground"> · {row.note}</span> : null}</span>
            <span className="shrink-0 font-mono tabular-nums">{usd(row.microUsd, language)}</span>
          </li>
        ))}
      </ul>
      {more > 0 ? <p className="text-micro text-muted-foreground" data-cost-amounts-more={more}>{t("desk.glance.more", { count: more })}</p> : null}
    </section>
  );
}
