// A bot's threads on the phone (drawing 14-5), from the pill of its conversation: what is going on now in the groups the core puts
// each thread in (내 차례, 읽을 것, 작업 중), the talk that came from outside the conversation by where it came from (외부 대화,
// contract B17), then the rest by the day each last moved, newest first. 개요's automations, projects, files and usage stay on
// the computer. A press opens the thread, whose back returns here.

import { ChevronDownIcon, ChevronRightIcon, SearchIcon } from "lucide-react";
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { dayWords } from "../components/desk/day-caption";
import { ThreadMark } from "../components/desk/thread-mark";
import { Elapsed } from "../components/elapsed";
import { StatusMark } from "../components/status-mark";
import { Input } from "../components/ui/input";
import { RowButton } from "../components/ui/row-button";
import { keepScroll, keptScroll, placeAt, scrollPlace } from "../conversationScroll";
import { sameDay } from "../deskThreads";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { agentGroupTitle } from "../navigation";
import { deskAskLine } from "../ownAsks";
import { useDimmed } from "./BotTalk";
import { MoreRows } from "./BotRoom";
import { threadLine } from "./BotsScreen";
import { goBack, openFoldedSession } from "./connection";
import { PageHead, SectionHead, TwoLineRow } from "./layout";
import { ConnectionLine } from "./OfflineText";
import type { PhoneBot, PhoneBotAsk, PhoneThreadRow } from "./protocol";
import { readMoreRows, useRoomRows } from "./roomRows";
import { useMissionWords } from "./rowMissions";
import { closeOverTalk, openMission, openThread, useOwnRows, usePhone } from "./store";

/** When a thread last moved, which the list orders and dates it by. */
const movedAt = (row: PhoneThreadRow): number => row.moved_at_unix_ms ?? row.last_reply_at_unix_ms ?? row.last_at_unix_ms;

/** One place talk came from outside the conversation: the hotkey, this computer's terminal, a program or a connection by its name. */
type OutsidePlace = { key: string; name: string; rows: PhoneThreadRow[] };

/** Where a thread's talk came from, as a key and whether it names itself; null for one of the bot's own. */
function placeKey(row: PhoneThreadRow): string | null {
  if (row.source === "hotkey") return "hotkey";
  if (row.outside === "terminal") return "terminal";
  const name = row.connection ?? (row.outside === "program" ? row.from : undefined);
  return name === undefined ? null : `name:${name}`;
}

/** The bot's threads laid out: the places outside talk came from, the newest first, and the rest by day. */
function laidOut(rows: readonly PhoneThreadRow[], now: ReadonlySet<number>, names: { hotkey: string; terminal: string }): { outside: OutsidePlace[]; days: PhoneThreadRow[][] } {
  const newest = [...rows].sort((a, b) => movedAt(b) - movedAt(a) || b.number - a.number);
  const places = new Map<string, OutsidePlace>();
  const days: PhoneThreadRow[][] = [];
  for (const row of newest) {
    const key = placeKey(row);
    if (key !== null) {
      const place = places.get(key) ?? { key, name: key === "hotkey" ? names.hotkey : key === "terminal" ? names.terminal : key.slice("name:".length), rows: [] };
      place.rows.push(row);
      places.set(key, place);
      continue;
    }
    if (now.has(row.number)) continue;
    const day = days.at(-1);
    if (day && sameDay(movedAt(day[0]!), movedAt(row))) day.push(row);
    else days.push([row]);
  }
  return { outside: [...places.values()], days };
}

/**
 * Whether a thread answers what is searched: its number (`#12`), its title, its first words or its last reply's line, in any case.
 * The one place the phone decides it.
 */
function matches(row: PhoneThreadRow, search: string): boolean {
  const number = /^#?(\d+)$/.exec(search)?.[1];
  if (number !== undefined && String(row.number).startsWith(number)) return true;
  const line = row.line?.kind === "text" ? row.line.text : row.line?.line;
  return [row.title, row.text, line].some((words) => words?.toLowerCase().includes(search.toLowerCase()));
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

export function BotThreadList({ bot }: { bot: PhoneBot }) {
  const { t } = useInterfaceTranslation();
  const dim = useDimmed();
  const host = usePhone((s) => s.room);
  const room = useRoomRows(bot);
  const own = useOwnRows();
  const [search, setSearch] = useState("");
  const wanted = search.trim();
  const list = useKeptPlace(`phone:${host ?? ""}:list:${bot.id}`);
  // A search reads back to the bot's oldest thread, one page at a time, while it stands.
  const connected = usePhone((s) => s.connected);
  const reads = wanted !== "" && connected && room.more && !room.reading && !room.failed;
  useEffect(() => {
    if (reads) readMoreRows(bot);
  }, [reads, bot.id]);
  // The groups are the core's one list of what stands where (`PhoneNotices`), as the 에이전트 tab reads it.
  const now = useMemo(() => {
    const asks = own.flatMap((one) => (one.kind === "desk_asks" ? one.rows.filter((row) => row.bot.id === bot.id).map((row) => row.ask) : []));
    const reads = own.flatMap((one) => (one.kind === "desk_reads" ? one.rows.filter((row) => row.bot.id === bot.id).map((row) => row.row) : []));
    const works = own.flatMap((one) => (one.kind === "desk_works" ? one.rows.filter((row) => row.bot.id === bot.id).map((row) => row.row) : []));
    return { asks, reads, works, numbers: new Set([...asks.map((ask) => ask.thread), ...reads.map((row) => row.number), ...works.map((row) => row.number)]) };
  }, [own, bot.id]);
  const { outside, days } = useMemo(() => laidOut(room.rows, now.numbers, { hotkey: t("ask.source.hotkey"), terminal: t("mobile.bots.terminal") }), [room.rows, now, t]);
  const found = useMemo(() => (wanted === "" ? null : [...room.rows].filter((row) => matches(row, wanted)).sort((a, b) => movedAt(b) - movedAt(a))), [room.rows, wanted]);
  const open = (thread: number) => openThread(bot.id, thread);
  const empty = found ? found.length === 0 : now.numbers.size === 0 && outside.length === 0 && days.length === 0;
  return (
    <main className="flex h-full flex-col" data-phone-bot-threads={bot.id}>
      <PageHead back={{ label: t("common.back"), onClick: () => goBack(closeOverTalk), tag: "threads" }} title={t("mobile.bots.threadsOf", { name: bot.name })} />
      <ConnectionLine dim={dim} waiting={false} />
      <div ref={list} className={cn("phone-safe-bottom flex min-h-0 flex-1 flex-col gap-lg overflow-auto overscroll-contain px-lg py-md", dim && "opacity-(--opacity-dimmed)")} aria-busy={dim}>
        <Input value={search} onChange={(event) => setSearch(event.target.value)} start={<SearchIcon />} placeholder={t("mobile.bots.search")} aria-label={t("mobile.bots.search")} enterKeyHint="search" autoComplete="off" autoCorrect="off" className="min-h-(--size-touch-target) shrink-0 text-title" data-phone-bot-search="true" />
        {found ? (
          <ul data-phone-bot-found={found.length}>{found.map((row) => <ThreadItem key={row.number} row={row} onOpen={() => open(row.number)} />)}</ul>
        ) : (
          <>
            <Group title={agentGroupTitle("needs_you", t)} count={now.asks.length} tag="needs_you">
              {now.asks.map((ask) => <AskItem key={ask.id} ask={ask} bot={bot} onOpen={() => open(ask.thread)} />)}
            </Group>
            <Group title={agentGroupTitle("done", t)} count={now.reads.length} tag="done">
              {now.reads.map((row) => <ThreadItem key={row.number} row={row} onOpen={() => open(row.number)} />)}
            </Group>
            <Group title={agentGroupTitle("working", t)} count={now.works.length} tag="working">
              {now.works.map((row) => <ThreadItem key={row.number} row={row} at={row.moved_at_unix_ms ?? row.last_at_unix_ms} onOpen={() => open(row.number)} />)}
            </Group>
            <Group title={t("mobile.bots.outside")} count={outside.length} tag="outside">
              {outside.map((place) => <PlaceItem key={place.key} place={place} onOpen={open} />)}
            </Group>
            {days.map((rows) => (
              <Group key={movedAt(rows[0]!)} title={<DayTitle at={movedAt(rows[0]!)} />} count={rows.length} tag="day">
                {rows.map((row) => <ThreadItem key={row.number} row={row} onOpen={() => open(row.number)} />)}
              </Group>
            ))}
          </>
        )}
        {empty && !room.reading && !room.more ? <p className="py-lg text-center text-body text-muted-foreground" role="status" data-phone-bot-threads-empty="true">{t(found ? "mobile.bots.searchNone" : "mobile.bots.threadsNone")}</p> : null}
        {room.reading ? <p role="status" className="text-center text-body text-muted-foreground" data-phone-bot-room-reading="true">{t("mobile.bots.reading")}</p> : room.more ? <div className="flex justify-center"><MoreRows room={room} bot={bot} /></div> : null}
      </div>
    </main>
  );
}

/** A group's name and how many it holds, over its rows; none while it holds none. */
function Group({ title, count, tag, children }: { title: ReactNode; count: number; tag: string; children: ReactNode }) {
  if (count === 0) return null;
  return (
    <section data-phone-bot-group={tag}>
      <SectionHead title={title} count={count} end />
      <ul className="flex flex-col">{children}</ul>
    </section>
  );
}

function DayTitle({ at }: { at: number }) {
  const { t, i18n } = useInterfaceTranslation();
  return <>{dayWords(at, t, i18n.language)}</>;
}

/** One row of the list, pressed whole: the thread's mark, its title over one line about it, and what its right end says. */
function Item({ mark, title, line, tone = "text-muted-foreground", end, anchor, onOpen, children, ...data }: { mark: ReactNode; title: string; line: ReactNode; tone?: string; end: ReactNode; /** What names the row for the place the list is left at. */ anchor: string; onOpen: () => void; children?: ReactNode } & Record<`data-${string}`, string | number | undefined>) {
  return (
    <li data-scroll-anchor={anchor} {...data}>
      <RowButton className="min-h-(--size-touch-target) px-none py-xs" onClick={onOpen}>
        <TwoLineRow
          lead={mark}
          head={<span className="min-w-0 truncate text-title font-medium text-foreground" data-phone-bot-item-title="true">{title}</span>}
          end={end}
          line={line ? <span className={cn("min-w-0 truncate", tone)} data-phone-bot-item-line="true">{line}</span> : null}
        />
      </RowButton>
      {children}
    </li>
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
  const numbered = bot.conversation?.number !== ask.thread;
  return <Item mark={<StatusMark mark="turn" />} title={ask.title} line={deskAskLine(ask, t)} tone="text-warning" end={numbered ? `#${ask.thread}` : null} anchor={ask.id} onOpen={open} data-phone-bot-item={ask.thread} />;
}

/** A thread: its last reply's line under its title and its number at the right, or for one at work (`at`) how long since it last moved. */
function ThreadItem({ row, at, onOpen }: { row: PhoneThreadRow; at?: number; onOpen: () => void }) {
  const { t } = useInterfaceTranslation();
  const mission = useMissionWords(row.number);
  const line = row.working_line ?? mission ?? threadLine(row, t);
  return <Item mark={<ThreadMark row={row} />} title={row.title} line={line} end={at !== undefined ? <Elapsed since={at} /> : row.source ? null : `#${row.number}`} anchor={String(row.number)} onOpen={onOpen} data-phone-bot-item={row.number} />;
}

/**
 * A place outside talk came from: its name, when its newest talk moved and what that says. One talk opens at a press; several open in
 * place, each its own row.
 */
function PlaceItem({ place, onOpen }: { place: OutsidePlace; onOpen: (thread: number) => void }) {
  const { t } = useInterfaceTranslation();
  const [open, setOpen] = useState(false);
  const [newest] = place.rows;
  if (!newest) return null;
  const many = place.rows.length > 1;
  const Chevron = open ? ChevronDownIcon : ChevronRightIcon;
  const line = many ? `${t("externalTools.posts", { count: place.rows.length })} · ${newest.title}` : newest.title;
  return (
    <Item
      mark={<ThreadMark row={newest} />} title={place.name} line={line}
      end={<span className="flex items-center gap-xs"><Elapsed since={movedAt(newest)} />{many ? <Chevron aria-hidden="true" className="size-(--size-icon)" /> : null}</span>}
      anchor={place.key} onOpen={() => (many ? setOpen(!open) : onOpen(newest.number))} data-phone-bot-place={place.key} data-phone-bot-place-open={open ? "true" : undefined}
    >
      {open ? <ul className="flex flex-col pl-lg">{place.rows.map((row) => <ThreadItem key={row.number} row={row} onOpen={() => onOpen(row.number)} />)}</ul> : null}
    </Item>
  );
}
