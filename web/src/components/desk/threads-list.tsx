// The right panel's 스레드 tab, its list (mission-168 T1, Doop frame 11): `스레드 찾기` finds a thread by its title, the
// words said in it or `#n`, and `거르기` keeps those opened in one way (어디서 연 스레드: 전체, 이 방에서, 자동화가, 외부 대화, or one
// place outside that 개요's row picked) and of one project, both kept by the core per bot (`desk.lane.bot_opened`,
// `bot_filters`). The threads stand in two groups, `진행 중 n` (in 내 차례, 읽을 것 or 작업 중) and `끝남 n`, the one that
// moved last first; what is listed is `useThreadPages`'s, one read per group.

import { ListFilterIcon, SearchIcon } from "lucide-react";
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { laterFirst, type ThreadPages } from "../../activityPages";
import type { Actions } from "../../actions";
import { botOf, botThreads, rowProjectNames, samePlace, threadCount } from "../../deskBots";
import type { ThreadsListPlace } from "../../deskRoom";
import { useInterfaceTranslation } from "../../i18n/client";
import type { DeskBotFilter, DeskBotPart, DeskJob, DeskOutsidePlace, DeskThreadRow, DeskThreadsOpened } from "../../snapshot";
import { useShellStore } from "../../store";
import { goingOn, takesThread, threadStands, useThreadPages, useWokenThreads, type KeptThreads } from "../../useThreadPages";
import { Button } from "../ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuLabel, DropdownMenuRadioGroup, DropdownMenuRadioItem, DropdownMenuSeparator, DropdownMenuTrigger } from "../ui/dropdown-menu";
import { Input } from "../ui/input";
import { placeName } from "./glance-connections";
import { GlanceGroup, GlancePageFrame } from "./glance-panel";
import { ThreadRow, type ThreadRowPresses } from "./thread-row";

const NO_PARTS: readonly DeskBotPart[] = [];
const NO_PLACES: readonly DeskOutsidePlace[] = [];
const ALL = "all";
const NONE = "none";
const PROJECT = "project:";
const PLACE = "place";

/** A project filter as its menu item's value, and back. */
const projectValue = (filter: DeskBotFilter | null): string => (filter === null ? ALL : filter.kind === "no_project" ? NONE : `${PROJECT}${filter.id}`);
const projectOf = (value: string): DeskBotFilter | null => (value === NONE ? { kind: "no_project" } : value.startsWith(PROJECT) ? { kind: "project", id: value.slice(PROJECT.length) } : null);

/** The words of each way a thread was opened, as `거르기` names it. */
const OPENED_WORDS = { room: "desk.threads.opened.room", automation: "desk.threads.opened.automation", outside: "desk.threads.opened.outside" } as const;

/** Where threads were opened as its menu item's value; one place outside is the one item that stands for it. */
const openedValue = (opened: DeskThreadsOpened | null): string => (opened === null ? ALL : opened.kind);

/** The threads that go on now, in 내 차례, 읽을 것 or 작업 중, as the core lists them. */
function useGoingOn(): ReadonlySet<number> {
  const section = useShellStore((s) => s.deskThreads);
  return useMemo(() => goingOn(section), [section]);
}

/** What the list's two reads had read when it last left the screen (`useActivityPages`'s `kept`), held by the tab while a thread stands over it. */
export type ThreadsListPages = { going: KeptThreads; over: KeptThreads };

/**
 * Each group's rows from both reads, each thread once, where the core lists it now: a thread that went on or ended since
 * a read stands in its group at once, before the read catches up.
 */
function groups(going: readonly DeskThreadRow[], over: readonly DeskThreadRow[], now: ReadonlySet<number>, woken: ReadonlySet<number>, opened: DeskThreadsOpened | null): { going: DeskThreadRow[]; over: DeskThreadRow[] } {
  const seen = new Map<number, DeskThreadRow>();
  for (const row of [...going, ...over]) {
    const held = seen.get(row.number);
    if (!held || held.rev < row.rev) seen.set(row.number, row);
  }
  const rows = [...seen.values()].sort(laterFirst);
  const stands = new Map(rows.map((row) => [row.number, threadStands(row, now, woken)]));
  return { going: rows.filter((row) => takesThread(stands.get(row.number)!, true, opened)), over: rows.filter((row) => takesThread(stands.get(row.number)!, false, opened)) };
}

/**
 * The list's two reads as one for what stands at its foot: reading while either reads, failed while either failed, the
 * threads neither could read whole counted together, and `다시 시도` reading again each that failed or left threads unread.
 */
function bothReads(going: ThreadPages, over: ThreadPages): ThreadPages {
  const reads = [going, over];
  const state = reads.some((pages) => pages.state === "reading") ? "reading" : reads.some((pages) => pages.state === "failed") ? "failed" : "ready";
  const onRetry = () => reads.filter((pages) => pages.state === "failed" || pages.unreadable > 0).forEach((pages) => pages.onRetry());
  return { rows: [...going.rows, ...over.rows], hits: over.hits, more: going.more || over.more, unreadable: going.unreadable + over.unreadable, state, onMore: over.onMore, onRetry };
}

/** A group's count: what it lists once read whole, else the core's count; none while a find still reads. */
const counted = (pages: ThreadPages & { total: number | null }, rows: number): number | null => (pages.more || pages.state !== "ready" ? pages.total : rows);

/**
 * The 스레드 tab's list. `kept` is where the operator left it (its words and scroll, `deskRoom.threadsList`), which it
 * starts from, and `onLeave` hears where it is left when a thread opens over it or another tab comes in front.
 */
export function ThreadsList({ bot, jobs, presses, actions, kept, pages, onLeave }: { bot: string; jobs: Readonly<Record<string, DeskJob>>; presses: ThreadRowPresses; actions: Actions; kept: ThreadsListPlace; pages?: ThreadsListPages; onLeave: (place: ThreadsListPlace) => void }) {
  const { t } = useInterfaceTranslation();
  const [find, setFind] = useState(kept.find);
  const words = find.trim();
  const field = useRef<HTMLInputElement>(null);
  const scroller = useRef<HTMLDivElement>(null);
  const start = useShellStore((s) => botOf(s.desk, bot)?.project?.id ?? null);
  const filter = useShellStore((s) => s.desk?.lane.bot_filters?.[bot] ?? null);
  // The lane keeps no pick of the room's own conversation (`DeskThreadsOpened::keepable`).
  const opened = useShellStore((s) => (s.desk?.lane.bot_opened?.[bot] ?? null) as DeskThreadsOpened | null);
  const ask = { bot, place: "all" as const, filter, opened, find };
  const going = useThreadPages({ ...ask, ongoing: true, kept: pages?.going });
  const over = useThreadPages({ ...ask, ongoing: false, kept: pages?.over });
  const now = useGoingOn();
  const woken = useWokenThreads();
  const rows = useMemo(() => groups(going.rows, over.rows, now, woken, opened), [going.rows, over.rows, now, woken, opened]);
  const hits = useMemo(() => new Map([...going.hits, ...over.hits]), [going.hits, over.hits]);
  const readOn = useReadOn(scroller, going, over);
  // Where the operator left the list: its scroll stands again once what stood there was read.
  const left = useRef({ find, scroll: kept.scroll, restored: kept.scroll === 0 });
  left.current.find = find;
  const ready = going.state === "ready" && over.state === "ready";
  useLayoutEffect(() => {
    const box = scroller.current;
    if (!ready || left.current.restored || !box) return;
    left.current.restored = true;
    box.scrollTop = left.current.scroll;
  }, [ready]);
  const leave = useRef(onLeave);
  leave.current = onLeave;
  // The scroll is kept as it moves, since the box is gone by the time the list leaves.
  const onScroll = () => {
    if (left.current.restored && scroller.current) left.current.scroll = scroller.current.scrollTop;
    readOn();
  };
  useEffect(() => () => leave.current({ find: left.current.find, scroll: left.current.scroll }), []);
  const filtered = filter !== null || opened !== null;
  const empty = rows.going.length + rows.over.length === 0;
  const clear = () => {
    if (words) {
      setFind("");
      field.current?.focus();
      return;
    }
    actions.deskBotPicks(bot, { filter: null, opened: null });
  };
  const row = (one: DeskThreadRow) => {
    const hit = words === "" ? undefined : hits.get(one.number);
    return (
      <ThreadRow
        key={one.number} thread={one.number} row={one} jobs={jobs} found={hit ? { text: hit.text, term: words } : null}
        projects={rowProjectNames(one, start).projects.filter((project) => filter?.kind !== "project" || project.id !== filter.id)}
        presses={hit?.item === undefined ? presses : { ...presses, onOpen: (thread) => actions.openDeskThread(thread, bot, { item: hit.item, exact: true }) }}
      />
    );
  };
  const goingName = t("desk.threads.going");
  const overName = t("desk.threads.over");
  const byAutomation = opened?.kind === "automation";
  const automationName = t("desk.threads.byAutomation");
  const goingCount = counted(going, rows.going.length);
  const overCount = counted(over, rows.over.length);
  const automationCount = goingCount === null || overCount === null ? null : goingCount + overCount;
  return (
    <GlancePageFrame
      title={t("desk.roomPanel.tab.threads")}
      scrollRef={scroller}
      onScroll={onScroll}
      data-desk-threads-list={bot}
      head={(
        <div className="flex shrink-0 items-center gap-sm px-lg pt-md">
          <Input ref={field} type="search" look="sunken" className="min-w-0 flex-1" start={<SearchIcon aria-hidden="true" />} value={find} placeholder={t("desk.threads.find")} aria-label={t("desk.threads.find")} onChange={(event) => setFind(event.target.value)} data-desk-threads-find="true" />
          <ThreadsFilter bot={bot} filter={filter} opened={opened} actions={actions} />
        </div>
      )}
    >
      {byAutomation ? (
        // 거르기 › 자동화가 (S17, Doop frame mN_3Rr61nf): one group naming what it lists, the threads automations opened, resting ones included.
        rows.going.length + rows.over.length > 0 ? <GlanceGroup name={<GroupName name={automationName} count={automationCount} after={t("desk.threads.byAutomationResting")} />} label={automationName} data-desk-threads-group="automation">{[...rows.going, ...rows.over].map(row)}</GlanceGroup> : null
      ) : (
        <>
          {rows.going.length > 0 ? <GlanceGroup name={<GroupName name={goingName} count={counted(going, rows.going.length)} />} label={goingName} data-desk-threads-group="going">{rows.going.map(row)}</GlanceGroup> : null}
          {rows.over.length > 0 ? <GlanceGroup name={<GroupName name={overName} count={counted(over, rows.over.length)} />} label={overName} data-desk-threads-group="over">{rows.over.map(row)}</GlanceGroup> : null}
        </>
      )}
      <ReadState pages={bothReads(going, over)} finding={words !== ""} empty={empty ? (
        <span className="flex min-w-0 flex-wrap items-center gap-sm" data-desk-threads-empty={words ? "find" : filtered ? "filter" : "none"}>
          {t(words ? "desk.threads.none" : filtered ? "desk.threads.filtered" : "desk.threads.empty")}
          {words || filtered ? <Button variant="text-link" size="inline" onClick={clear} data-desk-threads-clear="true">{t(words ? "desk.threads.clear" : "desk.threads.showAll")}</Button> : null}
        </span>
      ) : null} />
    </GlancePageFrame>
  );
}

/** A group's name with how many it holds beside it (`진행 중 4`, frame 11), none while it is not known. */
function GroupName({ name, count, after }: { name: string; count: number | null; after?: string }) {
  return <>{name}{count === null ? null : <>{" "}<span className="tabular-nums" data-desk-glance-group-count={count}>{count}</span></>}{after ? ` · ${after}` : null}</>;
}

/**
 * `거르기` (frame 11): a menu of where the threads were opened, with how many each holds (`desk_threads.bots[].opened`),
 * and of the projects they worked in (`parts`), the picks kept by the core. Its button names what is picked, `전체` while
 * nothing is.
 */
function ThreadsFilter({ bot, filter, opened, actions }: { bot: string; filter: DeskBotFilter | null; opened: DeskThreadsOpened | null; actions: Actions }) {
  const { t } = useInterfaceTranslation();
  const own = useShellStore((s) => botThreads(s.deskThreads, bot));
  const counts = own?.opened ?? null;
  const parts = own?.parts ?? NO_PARTS;
  const places = own?.outside ?? NO_PLACES;
  const outsideNames = places.map((place) => placeName(place, t));
  const picked = openedValue(opened);
  const project = projectValue(filter);
  const projectLabel = filter === null ? null : filter.kind === "no_project" ? t("deskBots.filter.none") : (parts.find((part) => part.project?.id === filter.id)?.project?.label ?? filter.id);
  // The place picked as the core lists it now, its name the one its newest thread wrote under, with its count.
  const kept = opened?.kind === PLACE ? (places.find((place) => samePlace(place, opened)) ?? null) : null;
  const openedLabel = opened === null ? null : opened.kind === PLACE ? placeName(kept ?? opened, t) : t(OPENED_WORDS[opened.kind]);
  const label = [openedLabel, projectLabel].filter(Boolean).join(" · ") || t("desk.threads.all");
  const count = (value: number | undefined): ReactNode => (value === undefined ? null : value);
  const pickOpened = (value: string) => {
    if (value === PLACE) return;
    actions.deskBotOpened(bot, value === ALL ? null : ({ kind: value } as DeskThreadsOpened));
  };
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button variant="outline" className="min-w-0 max-w-[50%] shrink-0 gap-xs" aria-label={`${t("desk.threads.filter")}: ${label}`} data-desk-threads-filter={picked === ALL && project === ALL ? ALL : [picked, project].join(" ")}>
          <ListFilterIcon aria-hidden="true" />
          <span className="min-w-0 truncate">{label}</span>
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="w-(--size-pr-popover)" data-desk-threads-filter-menu="true">
        <DropdownMenuLabel>{t("desk.threads.opened")}</DropdownMenuLabel>
        <DropdownMenuRadioGroup value={picked} onValueChange={pickOpened}>
          <DropdownMenuRadioItem value={ALL} indicator="check" trailing={threadCount(own)} data-desk-threads-opened={ALL}>{t("desk.threads.all")}</DropdownMenuRadioItem>
          <DropdownMenuRadioItem value="room" indicator="check" trailing={count(counts?.room)} data-desk-threads-opened="room">{t("desk.threads.opened.room")}</DropdownMenuRadioItem>
          <DropdownMenuRadioItem value="automation" indicator="check" trailing={count(counts?.automation)} data-desk-threads-opened="automation">{t("desk.threads.opened.automation")}</DropdownMenuRadioItem>
          <DropdownMenuRadioItem value="outside" indicator="check" trailing={count(counts?.outside)} data-desk-threads-opened="outside">
            <span className="min-w-0 truncate">{outsideNames.length > 0 ? t("desk.threads.opened.outsideFrom", { names: outsideNames.join(", ") }) : t("desk.threads.opened.outside")}</span>
          </DropdownMenuRadioItem>
          {opened?.kind === PLACE ? <DropdownMenuRadioItem value={PLACE} indicator="check" trailing={kept?.threads ?? null} data-desk-threads-opened={PLACE}>{placeName(kept ?? opened, t)}</DropdownMenuRadioItem> : null}
        </DropdownMenuRadioGroup>
        {parts.length > 0 || filter !== null ? (
          <>
            <DropdownMenuSeparator />
            <DropdownMenuLabel>{t("desk.threads.projects")}</DropdownMenuLabel>
            <DropdownMenuRadioGroup value={project} onValueChange={(value) => actions.deskBotFilter(bot, projectOf(value))}>
              <DropdownMenuRadioItem value={ALL} indicator="check" data-desk-threads-project={ALL}>{t("desk.threads.allProjects")}</DropdownMenuRadioItem>
              {parts.map(({ project: one, threads }) => (
                <DropdownMenuRadioItem key={one?.id ?? NONE} value={one ? `${PROJECT}${one.id}` : NONE} indicator="check" trailing={threads} data-desk-threads-project={one?.id ?? NONE}>
                  <span className="min-w-0 truncate">{one?.label ?? t("deskBots.filter.none")}</span>
                </DropdownMenuRadioItem>
              ))}
            </DropdownMenuRadioGroup>
          </>
        ) : null}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

/**
 * What stands at a list's foot while it reads, could not read, holds nothing (`empty`) or found all it could but in
 * `unreadable` threads, whose record the core could not read whole, so nothing found there is no answer.
 */
export function ReadState({ pages, finding = false, empty }: { pages: ThreadPages; finding?: boolean; empty: ReactNode }) {
  const unreadable = pages.unreadable;
  const { t } = useInterfaceTranslation();
  const unread = pages.state === "ready" && unreadable > 0;
  if (pages.state === "ready" && !unread && (empty === null || pages.rows.length > 0 || pages.more)) return null;
  return (
    <div role="status" className="flex min-w-0 items-center gap-sm text-caption text-muted-foreground" data-desk-threads-state={pages.state}>
      {pages.state === "ready" && !unread ? empty : pages.state === "reading" ? t(finding ? "desk.threads.finding" : "desk.threads.reading") : (
        <>
          <span data-desk-threads-unreadable={unread ? unreadable : undefined}>{unread ? t("desk.threads.unreadable", { count: unreadable }) : t("desk.list.readFailed")}</span>
          <Button variant="text-link" size="inline" onClick={pages.onRetry} data-desk-threads-retry="true">{t("common.retry")}</Button>
        </>
      )}
    </div>
  );
}

/** How close to its end a list reads its next page, so the operator does not wait at the foot. */
const NEAR_PX = 240;

/** Reads on as the list is scrolled near its end, and while what was read does not fill it: each of `lists` in turn, the first until it is whole. */
export function useReadOn(scroller: React.RefObject<HTMLDivElement | null>, ...lists: ThreadPages<unknown>[]): () => void {
  const near = () => {
    const box = scroller.current;
    const next = lists.find((pages) => pages.more || pages.state !== "ready");
    if (next?.more && next.state === "ready" && box && box.scrollHeight - box.scrollTop - box.clientHeight < NEAR_PX) next.onMore();
  };
  useEffect(near, lists.flatMap((pages) => [pages.more, pages.state, pages.rows, pages.onMore]));
  return near;
}
