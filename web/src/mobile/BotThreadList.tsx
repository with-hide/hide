// A bot's threads on the phone (drawing 14-5), from the pill of its conversation: what is going on now in the groups the core puts
// each thread in (내 차례, 읽을 것, 작업 중), the talk that came from outside the conversation by where it came from (외부 대화,
// contract B17), then the rest by the day each last moved, newest first; or the threads a search finds. Every thread is the
// desktop lists' own row (`ThreadRowView`). 개요's automations, projects, files and usage stay on the computer. A press opens the
// thread, whose back returns here.

import { ChevronDownIcon, ChevronRightIcon, SearchIcon } from "lucide-react";
import { asksIn, askThread, lineFaceBot } from "../botTalk";
import { TalkFace, useTalkNames } from "../components/desk/bot-talk";
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode, type RefObject } from "react";
import { laterFirst } from "../activityPages";
import { agentProductName } from "../agentAdapters";
import { useReadOn } from "../components/desk/threads-list";
import { useDayWords } from "../components/desk/day-caption";
import { ThreadMark } from "../components/desk/thread-mark";
import { ThreadRowView, type ThreadRowFound } from "../components/desk/thread-row";
import { ThreadTime } from "../components/desk/thread-clock";
import { StatusMark } from "../components/status-mark";
import { Button } from "../components/ui/button";
import { Input } from "../components/ui/input";
import { RowButton } from "../components/ui/row-button";
import { keepScroll, keptScroll, placeAt, scrollPlace } from "../conversationScroll";
import { sameDay } from "../deskThreads";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { agentGroupTitle } from "../navigation";
import { deskAskLine } from "../ownAsks";
import type { DeskThreadHit } from "../snapshot";
import { useLimitWords } from "../deskLimit";
import { lineWords, overWork } from "../talkLines";
import { deskRowOf } from "./botDesk";
import { keptList, matches, useBotThreadPages, type BotThreadPages } from "./botThreadPages";
import { useDimmed } from "./BotTalk";
import { MoreRows } from "./BotRoom";
import { goBack, openFoldedSession } from "./connection";
import { PageHead, SectionHead, TwoLineRow } from "./layout";
import { ConnectionLine } from "./OfflineText";
import type { PhoneBot, PhoneBotAsk, PhoneThreadRow } from "./protocol";
import { readMoreRows, useRoomRows } from "./roomRows";
import { useMissionWords } from "./rowMissions";
import { closeOverTalk, openMission, openThread, outOfReach, useOwnRows, usePhone } from "./store";
import { PhoneAutomationsTab } from "./botAutomations";
import { Tabs, TabsList, TabsTrigger } from "../components/ui/tabs";

const NO_JOBS: Readonly<Record<string, never>> = {};
const NO_HITS: ReadonlyMap<number, DeskThreadHit> = new Map();

/** One place talk came from outside the conversation: the hotkey, this computer's terminal, a program or a connection by its name; `threads` may be more than `rows` holds, and `at` is null while nothing says when it moved. */
type OutsidePlace = { key: string; name: string | null; threads: number; at: number | null; rows: PhoneThreadRow[] };

const nameKey = (name: string): string => `name:${name}`;

/** Where a thread's talk came from, as a place's key; null for one of the bot's own. */
function placeKey(row: PhoneThreadRow): string | null {
  if (row.source === "hotkey") return "hotkey";
  if (row.outside === "terminal") return "terminal";
  const name = row.connection ?? (row.outside === "program" ? row.from : undefined);
  return name === undefined ? null : nameKey(name);
}

/** The places of `rows`, the hotkey first and then the one that moved last (contract B17), with what the computer says of each (`bot.outside`) where it does; the hotkey's
 * stands by its number (`bot.sources`) when its row did not fit the frame, since no page brings it. */
function placesOf(rows: readonly PhoneThreadRow[], { outside = [], sources = [] }: PhoneBot): OutsidePlace[] {
  const places = new Map<string, OutsidePlace>();
  for (const { place, name, threads, last_at_unix_ms: at } of outside) {
    const key = place === "hotkey" || place === "terminal" ? place : nameKey(name ?? "");
    const same = places.get(key);
    places.set(key, { key, name: name ?? null, threads: (same?.threads ?? 0) + threads, at: Math.max(same?.at ?? 0, at), rows: [] });
  }
  for (const row of [...rows].sort(laterFirst)) {
    const key = placeKey(row);
    if (key === null) continue;
    const place = places.get(key) ?? { key, name: key.startsWith("name:") ? key.slice("name:".length) : null, threads: 0, at: row.last_at_unix_ms, rows: [] };
    place.rows.push(row);
    places.set(key, { ...place, threads: Math.max(place.threads, place.rows.length) });
  }
  if (sources.length > 0 && !places.has("hotkey")) places.set("hotkey", { key: "hotkey", name: null, threads: 1, at: null, rows: [] });
  return [...places.values()].sort((a, b) => Number(b.key === "hotkey") - Number(a.key === "hotkey") || (b.at ?? 0) - (a.at ?? 0));
}

/** Keeps the list where it was left while a thread opened from it is read. */
function useKeptPlace(key: string) {
  const ref = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const box = ref.current;
    if (!box) return;
    const place = keptScroll(key);
    if (place) placeAt(box, place);
    return () => keepScroll(key, box.scrollTop > 0 ? scrollPlace(box) : null);
  }, [key]);
  return ref;
}

/** What a list draws, however its computer is asked: the threads found, or the bot's own newest first with the places outside talk came from. */
type Listed = {
  rows: readonly PhoneThreadRow[];
  hits: ReadonlyMap<number, DeskThreadHit>;
  places: readonly OutsidePlace[];
  /** Places the computer left out. */
  placesMore: number;
  /** More of `rows` can be read, so its oldest day is not whole. */
  more: boolean;
  /** Nothing is being read and none was missed. */
  settled: boolean;
  /** An open place whose rows are not all here asks for the rest. */
  onPlace: () => void;
  foot: ReactNode;
};

type Field = { search: string; words: string; setSearch: (search: string) => void; list: RefObject<HTMLDivElement | null> };

export function BotThreadList({ bot, tab = "threads" }: { bot: PhoneBot; /** The tab it opens on, 스레드 unless said (a gallery scene's 자동화). */ tab?: ListTab }) {
  const host = usePhone((s) => s.room);
  const kept = keptList(host, bot.id);
  const [search, show] = useState(kept.search);
  const list = useKeptPlace(`phone:${host ?? ""}:list:${bot.id}`);
  const field = { search, words: search.trim(), setSearch: (next: string) => { kept.search = next; show(next); }, list };
  return bot.listed === undefined ? <ListOfPosts bot={bot} tab={tab} {...field} /> : <ListOfThreads bot={bot} tab={tab} {...field} />;
}

/** The list's two tabs on the phone: its threads, and the bot's automations (S17). */
type ListTab = "threads" | "automations";

/** The threads of a computer that lists them by when each moved and finds the words in them. */
function ListOfThreads({ bot, words, tab, ...field }: { bot: PhoneBot; tab: ListTab } & Field) {
  const { t } = useInterfaceTranslation();
  const host = usePhone((s) => s.room);
  const kept = keptList(host, bot.id);
  const own = useBotThreadPages(bot, false, words, kept.room);
  const outside = useBotThreadPages(bot, true, words, kept.outside);
  const finding = words !== "";
  // A search reads both parts as one list; the whole list reads on through the bot's own threads, a place's as it is opened.
  const parts = finding ? [own, outside] : [own];
  const pages: BotThreadPages = {
    rows: finding ? [...own.rows, ...outside.rows].sort(laterFirst) : own.rows,
    hits: finding ? new Map([...own.hits, ...outside.hits]) : NO_HITS,
    more: parts.some((one) => one.more),
    unreadable: parts.reduce((count, one) => count + one.unreadable, 0),
    state: parts.some((one) => one.state === "failed") ? "failed" : parts.some((one) => one.state === "reading") ? "reading" : "ready",
    onMore: () => parts.forEach((one) => one.onMore()),
    onRetry: () => parts.forEach((one) => { if (one.state === "failed") one.onRetry(); }),
  };
  const away = usePhone(outOfReach);
  const onScroll = useReadOn(field.list, pages);
  const listed: Listed = {
    rows: pages.rows, hits: pages.hits, places: finding ? [] : placesOf(outside.rows, bot), placesMore: bot.outside_more ?? 0,
    more: pages.more, settled: pages.state === "ready" && !pages.more, onPlace: outside.onMore,
    foot: pages.state === "reading" ? <p role="status" className="px-lg text-center text-body text-muted-foreground" data-phone-bot-room-reading="true">{t(finding ? "desk.threads.finding" : "mobile.bots.reading")}</p>
      : pages.state === "failed" ? (
        <div role="status" className="flex items-center justify-center gap-sm px-lg text-body text-warning" data-phone-bot-more-failed="true">
          {t("desk.list.readFailed")}
          <Button variant="outline" size="sm" className="min-h-(--size-touch-target) rounded-full" disabled={away} onClick={pages.onRetry} data-phone-bot-more="true">{t("common.retry")}</Button>
        </div>
      ) : pages.unreadable > 0 ? <p role="status" className="px-lg text-center text-body text-warning" data-phone-bot-unreadable={pages.unreadable}>{t("desk.threads.unreadable", { count: pages.unreadable })}</p> : null,
  };
  return <ListPage bot={bot} listed={listed} placeholder={t("desk.threads.find")} onScroll={onScroll} words={words} start={tab} {...field} />;
}

/** The threads of a computer whose bots keep a list of posts (contract B25), read by number; a search reads back to the oldest of them, by what their rows say. */
function ListOfPosts({ bot, words, tab, ...field }: { bot: PhoneBot; tab: ListTab } & Field) {
  const { t } = useInterfaceTranslation();
  const room = useRoomRows(bot);
  const connected = usePhone((s) => s.connected);
  const reads = words !== "" && connected && room.more && !room.reading && !room.failed;
  useEffect(() => {
    if (reads) readMoreRows(bot);
  }, [reads, bot.id]);
  const newest = useMemo(() => [...room.rows].sort(laterFirst), [room.rows]);
  const listed: Listed = {
    rows: words === "" ? newest.filter((row) => placeKey(row) === null) : newest.filter((row) => matches(row, words)), hits: NO_HITS,
    places: words === "" ? placesOf(newest, bot) : [], placesMore: 0, more: room.more, settled: !room.reading && !room.more, onPlace: () => undefined,
    foot: room.reading ? <p role="status" className="text-center text-body text-muted-foreground" data-phone-bot-room-reading="true">{t("mobile.bots.reading")}</p> : room.more ? <div className="flex justify-center"><MoreRows room={room} bot={bot} /></div> : null,
  };
  return <ListPage bot={bot} listed={listed} placeholder={t("mobile.bots.search")} words={words} start={tab} {...field} />;
}

function ListPage({ bot, listed, placeholder, search, words, setSearch, list, onScroll, start }: { bot: PhoneBot; listed: Listed; placeholder: string; onScroll?: () => void; start: ListTab } & Field) {
  const { t } = useInterfaceTranslation();
  // `스레드 · 자동화` under the head (S17 frame `_SE5CABJbz`), the desktop panel's two tabs the phone draws; 스레드 first.
  const [tab, setTab] = useState<ListTab>(start);
  const day = useDayWords();
  const dim = useDimmed();
  const own = useOwnRows();
  // The groups are the core's one list of what stands where (`PhoneNotices`), as the 에이전트 tab reads it; talk from outside is in
  // none of them but 내 차례, as the pill counts it, since its place is 외부 대화 (contract B17), and the bot's own conversation, the
  // page this list stands over, in neither.
  const now = useMemo(() => {
    // A question stands in its room's bot's list, whichever bot asks it (`room`; PRD bot-to-bot-talk 5).
    const asks = own.flatMap((one) => (one.kind === "desk_asks" ? one.rows.filter((row) => row.room === bot.id).map((row) => row.ask) : []));
    const reads = own.flatMap((one) => (one.kind === "desk_reads" ? one.rows.filter((row) => row.bot.id === bot.id && row.row.source !== "conversation" && placeKey(row.row) === null).map((row) => row.row) : []));
    const works = own.flatMap((one) => (one.kind === "desk_works" ? one.rows.filter((row) => row.bot.id === bot.id && row.row.source !== "conversation" && placeKey(row.row) === null).map((row) => row.row) : []));
    return { asks, reads, works, numbers: new Set([...asks.map((ask) => askThread(ask)), ...reads.map((row) => row.number), ...works.map((row) => row.number)]) };
  }, [own, bot.id]);
  const finding = words !== "";
  const days = useMemo(() => {
    const days: PhoneThreadRow[][] = [];
    for (const row of finding ? [] : listed.rows) {
      if (now.numbers.has(row.number)) continue;
      const last = days.at(-1);
      if (last && sameDay(last[0]!.last_at_unix_ms, row.last_at_unix_ms)) last.push(row);
      else days.push([row]);
    }
    return days;
  }, [finding, listed.rows, now]);
  const open = (thread: number, item?: number) => openThread(bot.id, thread, item);
  const empty = finding ? listed.rows.length === 0 : now.numbers.size === 0 && listed.places.length === 0 && days.length === 0;
  return (
    <main className="flex h-full flex-col" data-phone-bot-threads={bot.id}>
      <PageHead back={{ label: t("common.back"), onClick: () => goBack(closeOverTalk), tag: "threads" }} title={t("mobile.bots.threadsOf", { name: bot.name })}>
        <Tabs value={tab} onValueChange={(value) => setTab(value as typeof tab)}>
          <TabsList className="grid w-full grid-flow-col auto-cols-fr" data-phone-bot-tabs="">
            <TabsTrigger value="threads" className="min-h-(--size-touch-target)" data-phone-bot-tab="threads">{t("desk.roomPanel.tab.threads")}</TabsTrigger>
            <TabsTrigger value="automations" className="min-h-(--size-touch-target)" data-phone-bot-tab="automations">{t("desk.roomPanel.tab.automations")}</TabsTrigger>
          </TabsList>
        </Tabs>
      </PageHead>
      <ConnectionLine />
      {tab === "automations" ? (
        <div className={cn("phone-safe-bottom flex min-h-0 flex-1 flex-col overflow-auto overscroll-contain py-md", dim && "opacity-(--opacity-dimmed)")}>
          <PhoneAutomationsTab bot={bot.id} name={bot.name} />
        </div>
      ) : (
      <div ref={list} onScroll={onScroll} className={cn("phone-safe-bottom flex min-h-0 flex-1 flex-col gap-lg overflow-auto overscroll-contain py-md", dim && "opacity-(--opacity-dimmed)")} aria-busy={dim}>
        <div className="shrink-0 px-lg">
          <Input value={search} onChange={(event) => setSearch(event.target.value)} start={<SearchIcon />} placeholder={placeholder} aria-label={placeholder} enterKeyHint="search" autoComplete="off" autoCorrect="off" className="min-h-(--size-touch-target) text-title" data-phone-bot-search="true" />
        </div>
        {finding ? (
          <ul data-phone-bot-found={listed.rows.length}>
            {listed.rows.map((row) => {
              const hit = listed.hits.get(row.number);
              return <ThreadItem key={row.number} row={row} found={hit ? { text: hit.text, term: words } : null} onOpen={() => open(row.number, hit?.item)} />;
            })}
          </ul>
        ) : (
          <>
            <Group title={agentGroupTitle("needs_you", t)} count={now.asks.length} tag="needs_you">
              {now.asks.map((ask) => <AskItem key={ask.id} ask={ask} bot={bot} onOpen={() => open(askThread(ask))} />)}
            </Group>
            <Group title={agentGroupTitle("done", t)} count={now.reads.length} tag="done">
              {now.reads.map((row) => <ThreadItem key={row.number} row={row} onOpen={() => open(row.number)} />)}
            </Group>
            <Group title={agentGroupTitle("working", t)} count={now.works.length} tag="working">
              {now.works.map((row) => <ThreadItem key={row.number} row={row} onOpen={() => open(row.number)} />)}
            </Group>
            <Group title={t("ask.overview.titleNone")} count={listed.places.length + listed.placesMore} tag="outside">
              {listed.places.map((place) => <PlaceItem key={place.key} place={place} thread={place.rows[0]?.number ?? (place.key === "hotkey" ? (bot.sources?.[0] ?? null) : null)} onRead={listed.onPlace} onOpen={open} />)}
            </Group>
            {days.map((rows, index) => (
              // The oldest day goes on past what was read, so it is not counted until it is whole.
              <Group key={rows[0]!.last_at_unix_ms} title={day(rows[0]!.last_at_unix_ms)} count={listed.more && index === days.length - 1 ? null : rows.length} tag="day">
                {rows.map((row) => <ThreadItem key={row.number} row={row} onOpen={() => open(row.number)} />)}
              </Group>
            ))}
          </>
        )}
        {empty && listed.settled ? <p className="px-lg py-lg text-center text-body text-muted-foreground" role="status" data-phone-bot-threads-empty="true">{t(finding ? "desk.threads.none" : "mobile.bots.threadsNone")}</p> : null}
        {listed.foot}
      </div>
      )}
    </main>
  );
}

/** A group's name and how many it holds, over its rows; none while it holds none. */
function Group({ title, count, tag, children }: { title: ReactNode; count: number | null; tag: string; children: ReactNode }) {
  if (count === 0) return null;
  return (
    <section data-phone-bot-group={tag}>
      <div className="px-lg"><SectionHead title={title} count={count} end /></div>
      <ul className="flex flex-col">{children}</ul>
    </section>
  );
}

/** A question of one of the bot's threads, in the warning colour; the press goes where its answer is given, as its line of 내 차례 does. */
function AskItem({ ask, bot, onOpen }: { ask: PhoneBotAsk; bot: PhoneBot; onOpen: () => void }) {
  const { t } = useInterfaceTranslation();
  const open = () => {
    if (ask.ask.kind === "mission") return openMission(ask.ask.mission);
    if (!openFoldedSession(ask.pane_id, ask.device_id, ask.ask.kind === "session" ? ask.ask.name : "")) onOpen();
  };
  // A question of the lasting conversation has no number for people.
  return (
    <li data-scroll-anchor={ask.id} data-phone-bot-item={ask.thread}>
      <ThreadRowView size="phone" number={ask.thread} title={ask.title} mark={<StatusMark mark="turn" />} words={{ tone: "ask", text: deskAskLine(ask, t), turn: null }} ask={ask} numbered={bot.conversation?.number !== ask.thread} onOpen={open} />
    </li>
  );
}

/** A thread, saying what its line in the conversation says, its mission's in place of its bot's, or the words a search found in it. */
function ThreadItem({ row, found = null, onOpen }: { row: PhoneThreadRow; found?: ThreadRowFound | null; onOpen: () => void }) {
  const { t, i18n } = useInterfaceTranslation();
  const ask = usePhone((s) => s.bots?.asks?.find((one) => asksIn(one, row.number)) ?? null);
  const resting = usePhone((s) => s.bots?.resting?.find((one) => asksIn(one, row.number)) ?? null);
  const live = usePhone((s) => s.botTurns[row.number] ?? null);
  const mission = useMissionWords(row.missions);
  const desk = useMemo(() => deskRowOf(row), [row]);
  const names = useTalkNames(row, true);
  // Bots talking to bots read on its line as on the desktop's, another bot leading it wearing its face (PRD bot-to-bot-talk 3).
  const limit = useLimitWords(desk.limit);
  const said = lineWords(desk, { limit, live, ask, resting, agent: agentProductName(row.agent) ?? "", jobs: NO_JOBS, talk: { names, language: i18n.language } }, t);
  const lead = lineFaceBot(desk);
  const words = overWork(said, mission);
  return (
    <li data-scroll-anchor={row.number} data-phone-bot-item={row.number}>
      <ThreadRowView size="phone" number={row.number} title={row.title} mark={<ThreadMark row={row} />} face={lead !== null ? <span className="flex h-lh shrink-0 items-center"><TalkFace bot={lead} row={row} size="line" /></span> : null} words={words} row={desk} ask={ask} found={found} onOpen={onOpen} />
    </li>
  );
}

/**
 * A place outside talk came from: its name, when its newest talk moved and what that says. One talk opens at a press; several open in
 * place, each its own row.
 */
function PlaceItem({ place, thread, onRead, onOpen }: { place: OutsidePlace; /** Its newest talk's number; null until it was read. */ thread: number | null; onRead: () => void; onOpen: (thread: number) => void }) {
  const { t } = useInterfaceTranslation();
  const [open, setOpen] = useState(false);
  const [newest] = place.rows;
  const many = place.threads > 1;
  const short = (open || thread === null) && place.rows.length < place.threads;
  useEffect(() => {
    if (short) onRead();
  }, [short, onRead]);
  const Chevron = open ? ChevronDownIcon : ChevronRightIcon;
  const name = place.name ?? t(place.key === "terminal" ? "common.terminal" : "ask.source.hotkey");
  const line = [many ? t("externalTools.posts", { count: place.threads }) : null, newest?.title].filter(Boolean).join(" · ");
  return (
    <li data-scroll-anchor={place.key} data-phone-bot-place={place.key} data-phone-bot-place-open={open ? "true" : undefined}>
      <RowButton className="min-h-(--size-touch-target) px-lg py-xs" aria-expanded={many ? open : undefined} onClick={() => (many || thread === null ? setOpen(!open) : onOpen(thread))}>
        <TwoLineRow
          lead={newest ? <ThreadMark row={newest} /> : <StatusMark mark="quiet" />}
          head={<span className="min-w-0 truncate text-subhead font-medium text-foreground">{name}</span>}
          end={<span className="flex items-center gap-xs">{place.at === null ? null : <ThreadTime at={place.at} />}{many ? <Chevron aria-hidden="true" className="size-(--size-icon)" /> : null}</span>}
          line={line ? <span className="min-w-0 truncate text-muted-foreground">{line}</span> : null}
        />
      </RowButton>
      {open ? <ul className="flex flex-col pl-lg">{place.rows.map((row) => <ThreadItem key={row.number} row={row} onOpen={() => onOpen(row.number)} />)}</ul> : null}
    </li>
  );
}
