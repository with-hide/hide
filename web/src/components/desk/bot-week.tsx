import { ChartColumnIcon, ChevronRightIcon } from "lucide-react";
import { agentProductName } from "../../agentAdapters";
import { EXAMPLE_WEEK, workedWeek, type BotWeekRead } from "../../botWeek";
import type { BotWeek } from "../../generated/hided-ws";
import { useInterfaceTranslation } from "../../i18n/client";
import { requireInterfaceLanguage, type InterfaceLanguage } from "../../i18n/locale";
import { cn } from "../../lib/utils";
import { costPrefix, dayHeights, durationWords, pricedUsd, tokenWords, usd } from "../../projectStatus";
import { RowButton } from "../ui/row-button";
import { AmountList, DayBars, Figure } from "../week-parts";
import { GlanceCrumb } from "./glance-panel";

// A bot's 최근 7일 (mission-134, Doop `dneUQ8rc5r`): one line at the foot of
// its 개요 (contract B19) and, pressed, the detail in 개요's place. Its money follows a
// project's cost rule (docs/ui-behavior/projects.md, B23) and is drawn from
// the parts a project's week is (`week-parts.tsx`).

/** What 개요 counts beside the core's week, from what the window holds: the bot's automation runs of the seven days. */
/** The bot's automation runs of the seven days as the window holds them; `cut` when that is a lower bound. */
export type WeekCounts = { automationRuns: number; automationFailed: number; cut: boolean };

/** The week's total as the rule draws it: `≈ $18.40`, `≥ $2.10` when only part is priced, `$0.00` when nothing was. */
export function weekTotal(week: BotWeek, language: InterfaceLanguage): string {
  return week.micro_usd > 0 ? `${costPrefix(week)} ${usd(week.micro_usd, language)}` : usd(0, language);
}

/**
 * The line (decisions 10, 12, 14): a quiet bar before the core's first reading, `–` while no reading has succeeded,
 * else a card with the week's total, its tokens and threads, the whole card one press that opens the detail (mission-168
 * frame 17). A bot whose
 * sessions made no call in the seven days shows the same line dimmed with fixed example figures and says so; it is
 * not pressed.
 */
export function BotWeekLine({ read, onOpen }: { read: BotWeekRead; onOpen: () => void }) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  if (read.state === "pending") return <div role="status" aria-label={t("projectTool.cost.reading")} className="h-(--size-control) rounded-sm bg-muted" data-bot-week="pending" />;
  if (read.state === "failed") {
    return (
      <div className="flex h-(--size-control) items-center gap-sm px-xs text-caption text-muted-foreground" data-bot-week="failed">
        {t("projectTool.week")}
        <span role="img" aria-label={t("projectTool.cost.failed")} className="font-semibold text-foreground">–</span>
      </div>
    );
  }
  const week = workedWeek(read);
  if (!week) {
    return (
      <div data-bot-week="example">
        <div aria-hidden="true" className="pointer-events-none select-none opacity-(--opacity-preview) saturate-25" data-bot-week-preview="true">
          <LineFace total={`≈ ${usd(EXAMPLE_WEEK.micro_usd, language)}`} rest={t("desk.glance.week.line", { tokens: tokenWords(language, EXAMPLE_WEEK.tokens), threads: EXAMPLE_WEEK.threads })} />
        </div>
        <p className="px-xs pt-xxs text-caption text-muted-foreground">{t("desk.glance.week.example")}</p>
      </div>
    );
  }
  return (
    <RowButton className="rounded-lg p-none" aria-label={t("desk.glance.week.open")} data-bot-week={week.bot} onClick={onOpen}>
      <LineFace total={weekTotal(week, language)} rest={t("desk.glance.week.line", { tokens: tokenWords(language, week.tokens), threads: week.threads })} chevron />
    </RowButton>
  );
}

/** The card's face (frame 17): a chart mark, `최근 7일` and the total, then the tokens and threads, and `›`. */
function LineFace({ total, rest, chevron = false }: { total: string; rest: string; chevron?: boolean }) {
  const { t } = useInterfaceTranslation();
  return (
    <span className="flex w-full min-w-0 items-center gap-md rounded-lg border border-border bg-card p-md text-left">
      <span aria-hidden="true" className="flex size-(--size-control) shrink-0 items-center justify-center rounded-md border border-border bg-background text-muted-foreground">
        <ChartColumnIcon className="size-(--size-icon-sm)" />
      </span>
      <span className="flex min-w-0 flex-1 flex-col">
        <span className="flex min-w-0 items-baseline gap-xs text-body font-semibold text-foreground">
          <span className="shrink-0">{t("projectTool.week")}</span>
          <span className="truncate tabular-nums" data-bot-week-total={total}>{total}</span>
        </span>
        <span className="truncate text-caption text-muted-foreground">{rest}</span>
      </span>
      {chevron ? <ChevronRightIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-subtle-foreground" /> : null}
    </span>
  );
}

/**
 * The detail in 개요's place (decision 11): `‹ 개요 › 최근 7일`, the total as an API-price conversion with its tokens,
 * the seven days' bars, four figures (threads and replies, sessions and working time, missions and ended, automation
 * runs and failed), by model, by project (`프로젝트 없음` among them) and the three costliest threads, each opening its
 * thread. Only this machine's calls count, as a project's cost.
 */
export function BotWeekDetail({ week, failed, counts, projectName, conversation = null, onThread, onBack }: {
  week: BotWeek;
  /** The latest reading failed: the last amounts stand, said so. */
  failed: boolean;
  counts: WeekCounts;
  /** A project's name as the window lists it, null when it lists none by that id. */
  projectName: (id: string) => string | null;
  /** The bot's lasting conversation, whose cost counts and whose number no one is shown: it reads as the bot (inventory Q-33). */
  conversation?: number | null;
  onThread: (thread: number) => void;
  onBack: () => void;
}) {
  const { t, i18n } = useInterfaceTranslation();
  const language = requireInterfaceLanguage(i18n.language);
  const notes = [t("projectTool.cost.apiEquivalent"), t("projectTool.week.tokens", { tokens: tokenWords(language, week.tokens) }), week.partial ? t("projectTool.cost.partial") : null, week.limited ? t("projectTool.cost.limited") : null, week.stale ? t("usage.history.stalePrice") : null, week.waiting ? t("usage.history.waitingPrice") : null, failed ? t("projectTool.cost.failedKept") : null].filter(Boolean);
  return (
    <section className="flex min-h-0 flex-1 flex-col" aria-label={t("projectTool.week")} data-bot-week-detail={week.bot}>
      <GlanceCrumb title={t("projectTool.week")} onBack={onBack} />
      <div className="flex min-h-0 flex-1 flex-col gap-md overflow-y-auto p-md text-caption">
        <section className="flex flex-col gap-xxs">
          <p className="text-headline font-semibold tabular-nums text-foreground" data-bot-week-total={week.micro_usd}>{weekTotal(week, language)}</p>
          <p className="text-micro text-muted-foreground">{notes.join(" · ")}</p>
          {week.unpriced_agents.length > 0 ? <p className="text-micro text-muted-foreground" data-bot-week-unpriced={week.unpriced_agents.length}>{t("projectTool.cost.unpriced", { agents: week.unpriced_agents.map((agent) => agentProductName(agent)).join(", ") })}</p> : null}
        </section>
        <DayBars days={week.days} heights={dayHeights(week.days)} />
        <div className="grid grid-cols-2 gap-xs">
          <Figure label={t("desk.glance.week.threads")} value={String(week.threads)} note={t("desk.glance.week.replies", { count: week.replies })} kind="threads" />
          <Figure label={t("desk.glance.week.sessions")} value={String(week.sessions)} note={t("desk.glance.week.worked", { time: durationWords(language, week.worked_ms) })} kind="sessions" />
          <Figure label={t("projectTool.week.missions")} value={String(week.missions)} note={t("desk.glance.ended", { count: week.missions_ended })} kind="missions" />
          <Figure label={t("desk.glance.week.automationRuns")} value={counts.cut ? t("desk.glance.week.atLeast", { count: counts.automationRuns }) : String(counts.automationRuns)} note={t("desk.glance.week.automationFailed", { count: counts.automationFailed })} kind="automations" />
        </div>
        <div className="grid grid-cols-2 gap-md">
          <AmountList title={t("projectTool.cost.models")} rows={week.models.map((row) => ({ key: `${row.agent}:${row.model ?? ""}`, name: row.model ?? t("projectTool.cost.unnamedModel"), note: agentProductName(row.agent), microUsd: row.micro_usd }))} more={week.models_more} kind="models" />
          <AmountList title={t("desk.glance.week.projects")} rows={week.projects.map((row) => ({ key: row.workspace_id ?? "", name: row.workspace_id === null ? t("deskBots.filter.none") : (projectName(row.workspace_id) ?? t("desk.glance.week.projectGone")), note: null, microUsd: row.micro_usd }))} more={week.projects_more} kind="projects" />
        </div>
        {week.costly.length > 0 ? (
          <section className="flex min-w-0 flex-col gap-xs" data-bot-week-costly={week.costly.length}>
            <h3 className="font-medium text-subtle-foreground">{t("desk.glance.week.costly")}</h3>
            <ul className="flex min-w-0 flex-col">
              {week.costly.map((thread) => (
                <li key={thread.number}>
                  <RowButton className="gap-sm px-none" data-bot-week-thread={thread.number} onClick={() => onThread(thread.number)}>
                    <span className="min-w-0 flex-1 truncate text-foreground">{thread.number === conversation ? null : <span className="text-muted-foreground">#{thread.number} </span>}{thread.title}</span>
                    <span className={cn("shrink-0 font-mono tabular-nums text-foreground")}>{pricedUsd(thread, language) ?? t("projectTool.cost.noPrice")}</span>
                  </RowButton>
                </li>
              ))}
            </ul>
          </section>
        ) : null}
        <p className="text-micro text-muted-foreground">{t("projectTool.cost.otherDevice")}</p>
      </div>
    </section>
  );
}
