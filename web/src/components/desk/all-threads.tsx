// `개요 › 모든 스레드` (contract B20, drawing 10): every thread started in Hide with the bot, the one that moved last
// first, under its day. The field finds one by its title, its number or any word written in it, and the chips keep one
// project's, the room's filter the core keeps (`desk.lane.bot_filters`). What is listed is `useThreadPages`'s.

import { SearchIcon } from "lucide-react";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import type { Actions } from "../../actions";
import { botOf, botThreads, rowProjectNames } from "../../deskBots";
import { sameDay } from "../../deskThreads";
import { useInterfaceTranslation } from "../../i18n/client";
import type { DeskBotFilter, DeskBotPart, DeskJob, DeskThreadRow } from "../../snapshot";
import { useShellStore } from "../../store";
import type { ThreadPages } from "../../activityPages";
import { useThreadPages } from "../../useThreadPages";
import { Button } from "../ui/button";
import { Input } from "../ui/input";
import { ToggleGroup, ToggleGroupItem } from "../ui/toggle-group";
import { useDayWords } from "./day-caption";
import { GlanceGroup, GlancePageFrame } from "./glance-panel";
import { ThreadRow, type ThreadRowPresses } from "./thread-row";

const NO_PARTS: readonly DeskBotPart[] = [];
const ALL = "all";
const NONE = "none";
const PROJECT = "project:";

/** A project's chip: a caption over the list, the picked one lit by its fill alone (drawing 10). */
const CHIP = "max-w-full text-caption font-normal data-[state=on]:border-border";

const chipOf = (filter: DeskBotFilter | null): string => (filter === null ? ALL : filter.kind === "no_project" ? NONE : `${PROJECT}${filter.id}`);
const filterOf = (chip: string): DeskBotFilter | null => (chip === NONE ? { kind: "no_project" } : chip.startsWith(PROJECT) ? { kind: "project", id: chip.slice(PROJECT.length) } : null);

/** The rows under the day each last moved on, in the order they came. */
function byDay(rows: readonly DeskThreadRow[]): { at: number; rows: DeskThreadRow[] }[] {
  const days: { at: number; rows: DeskThreadRow[] }[] = [];
  for (const row of rows) {
    const day = days.at(-1);
    if (day && sameDay(day.at, row.last_at_unix_ms)) day.rows.push(row);
    else days.push({ at: row.last_at_unix_ms, rows: [row] });
  }
  return days;
}

export function AllThreads({ bot, jobs, presses, actions, onBack, onFold }: { bot: string; jobs: Readonly<Record<string, DeskJob>>; presses: ThreadRowPresses; actions: Actions; onBack: () => void; onFold: () => void }) {
  const { t } = useInterfaceTranslation();
  const day = useDayWords();
  const [find, setFind] = useState("");
  const words = find.trim();
  const field = useRef<HTMLInputElement>(null);
  const own = useShellStore((s) => botThreads(s.deskThreads, bot));
  const start = useShellStore((s) => botOf(s.desk, bot)?.project?.id ?? null);
  const filter = useShellStore((s) => s.desk?.lane.bot_filters?.[bot] ?? null);
  const pages = useThreadPages({ bot, filter, find });
  const days = useMemo(() => byDay(pages.rows), [pages.rows]);
  const scroller = useRef<HTMLDivElement>(null);
  const onScroll = useReadOn(scroller, pages);
  const parts = own?.parts ?? NO_PARTS;
  const picked = chipOf(filter);
  // One project alone, or none, leaves nothing to choose between.
  const chips = parts.filter((part) => part.threads > 0 || chipOf(part.project ? { kind: "project", id: part.project.id } : { kind: "no_project" }) === picked);
  const pick = (chip: string) => actions.deskBotFilter(bot, filterOf(chip));
  return (
    <GlancePageFrame
      title={t("desk.threads.title")}
      onBack={onBack}
      onFold={onFold}
      scrollRef={scroller}
      onScroll={onScroll}
      data-desk-all-threads={bot}
      head={(
        <div className="flex shrink-0 flex-col gap-sm px-lg pt-md">
          <Input ref={field} type="search" start={<SearchIcon aria-hidden="true" />} value={find} placeholder={t("desk.threads.find")} aria-label={t("desk.threads.find")} onChange={(event) => setFind(event.target.value)} data-desk-threads-find="true" />
          {chips.length > 1 || filter !== null ? (
            <ToggleGroup type="single" variant="chip" value={picked} onValueChange={(next) => pick(next || ALL)} aria-label={t("desk.threads.filter")} data-desk-threads-filter={picked}>
              <ToggleGroupItem variant="chip" size="default" value={ALL} className={CHIP}>{t("desk.threads.all")}{own?.listed === undefined ? null : <span className="tabular-nums">{own.listed}</span>}</ToggleGroupItem>
              {chips.map(({ project, threads }) => (
                <ToggleGroupItem key={project?.id ?? NONE} variant="chip" size="default" value={project ? `${PROJECT}${project.id}` : NONE} className={CHIP}>
                  <span className="min-w-0 truncate">{project?.label ?? t("deskBots.filter.none")}</span><span className="tabular-nums">{threads}</span>
                </ToggleGroupItem>
              ))}
            </ToggleGroup>
          ) : null}
        </div>
      )}
    >
      {days.map(({ at, rows }, index) => (
        // The oldest day on screen goes on past what was read, so it is not counted until it is whole.
        <GlanceGroup key={day(at)} name={day(at)} count={pages.more && index === days.length - 1 ? null : rows.length} label={day(at)} data-desk-threads-day={rows.length}>
          {rows.map((row) => {
            const hit = words === "" ? undefined : pages.hits.get(row.number);
            return (
              <ThreadRow
                key={row.number} thread={row.number} row={row} jobs={jobs} end="number" found={hit ? { text: hit.text, term: words } : null}
                projects={rowProjectNames(row, start).projects.filter((project) => filter?.kind !== "project" || project.id !== filter.id)}
                presses={hit?.item === undefined ? presses : { ...presses, onOpen: (thread) => actions.openDeskThread(thread, bot, { item: hit.item, exact: true }) }}
              />
            );
          })}
        </GlanceGroup>
      ))}
      <ReadState pages={pages} finding={words !== ""} empty={(
        <span className="flex min-w-0 flex-wrap items-center gap-sm" data-desk-threads-empty={words ? "find" : "filter"}>
          {t(words ? "desk.threads.none" : "deskBots.filter.empty")}
          <Button variant="text-link" size="inline" onClick={() => { if (words) { setFind(""); field.current?.focus(); } else pick(ALL); }} data-desk-threads-clear="true">{t(words ? "desk.threads.clear" : "deskBots.filter.clear")}</Button>
        </span>
      )} />
    </GlancePageFrame>
  );
}

/**
 * What stands at a list's foot while it reads, could not read, holds nothing (`empty`) or found all it could but in
 * `unreadable` threads, whose record the core could not read whole, so nothing found there is no answer.
 */
export function ReadState({ pages, finding = false, empty }: { pages: ThreadPages; finding?: boolean; empty: ReactNode }) {
  const { t } = useInterfaceTranslation();
  const unread = pages.state === "ready" && pages.unreadable > 0;
  if (pages.state === "ready" && !unread && (pages.rows.length > 0 || pages.more)) return null;
  return (
    <div role="status" className="flex min-w-0 items-center gap-sm text-caption text-muted-foreground" data-desk-threads-state={pages.state}>
      {pages.state === "ready" && !unread ? empty : pages.state === "reading" ? t(finding ? "desk.threads.finding" : "desk.threads.reading") : (
        <>
          <span data-desk-threads-unreadable={unread ? pages.unreadable : undefined}>{unread ? t("desk.threads.unreadable", { count: pages.unreadable }) : t("desk.list.readFailed")}</span>
          <Button variant="text-link" size="inline" onClick={pages.onRetry} data-desk-threads-retry="true">{t("common.retry")}</Button>
        </>
      )}
    </div>
  );
}

/** How close to its end a list reads its next page, so the operator does not wait at the foot. */
const NEAR_PX = 240;

/** Reads on as the list is scrolled near its end, and while what was read does not fill it. */
export function useReadOn(scroller: React.RefObject<HTMLDivElement | null>, { more, state, rows, onMore }: ThreadPages<unknown>): () => void {
  const near = () => {
    const box = scroller.current;
    if (more && state === "ready" && box && box.scrollHeight - box.scrollTop - box.clientHeight < NEAR_PX) onMore();
  };
  useEffect(near, [more, state, rows, onMore]);
  return near;
}
