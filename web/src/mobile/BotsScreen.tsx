// The phone's bots (PRD Hide Bot 2 B35-B37, B40; Doop P1, P2, P4, P5): the
// 에이전트 tab's bot section, the bots as tiles with their dots above the agent
// rows as the desktop sidebar's bots stand above its task list (mission-131,
// operator decision 2026-12-06), a bot's room with its threads oldest first
// under their day and a box for a new post, and the bot rows of 내 차례. No `+`
// (D-38): bots are made on the desktop, and a question is counted in 내 차례
// only. Everything drawn is the core's (`bots` frame); the words are the
// desktop's.

import type { TFunction } from "i18next";
import { ChevronRightIcon, KeyboardIcon } from "lucide-react";
import { goBack, openAddress, openPrPage } from "./connection";
import { mentionWords } from "../desk";
import { useContext, useEffect, useMemo, useRef } from "react";
import { useElapsed } from "../components/elapsed";
import { QUIET_LINE_TONE } from "../agentRow";
import { SessionRowBody } from "../components/session-row";
import { StatusMark } from "../components/status-mark";
import { BotTileBody, botTileClass } from "../components/sidebar-bots";
import { DeskEmpty } from "../components/desk/desk-chat";
import { DeskThreadList } from "../components/desk/desk-thread-list";
import type { RowPulls } from "../components/desk/thread-child-work";
import { ThreadMark } from "../components/desk/thread-mark";
import { Button } from "../components/ui/button";
import { RowOverlayButton } from "../components/ui/row-button";
import { useConversationFoot } from "../useConversationFoot";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { deskAskLine, deskReadSince } from "../ownAsks";
import { threadWorkWords } from "../deskThreads";
import { BotFace } from "./BotFace";
import { BotBoxComposer, useBotBar } from "./BotBox";
import { deskRowOf } from "./botDesk";
import { botTilesOf, computerChip, type BotFaceOf, type BotTileOf, type GatheredHost } from "./gather";
import { DeviceTag, MissionRowChip } from "./parts";
import { OtherRowMissions } from "./rowMissions";
import { missionListed } from "../notices";
import { boxKey, readOlderRows, refreshRoomRows, sendBot } from "./botThreads";
import { botLink } from "./hosts";
import { ConnectionLine } from "./OfflineText";
import { PageHead } from "./layout";
import type { Presence } from "./presence";
import type { PhoneBot, PhoneBotAsk, PhoneMission, PhoneThreadRow } from "./protocol";
import type { SessionPull } from "../snapshot";
import { closeBot, openBot, openMission, openThread, setBotDraft, usePhone } from "./store";

const NO_PULLS: readonly SessionPull[] = [];

/** A bot's tile in the section, with the computer it runs on; `here` is the computer this page is open on. */
export type BotTileItem = { host: GatheredHost | null; here: boolean; bot: BotTileOf };

/**
 * The tiles of the 에이전트 tab's bot section: the open computer's bots, then, on 모든 기기 (`gathered`), every other computer's whose
 * `bots` frame came, each computer's in its own order and the computers in the order the phone keeps them (mission-131).
 */
export function botTileItems(here: readonly PhoneBot[] | undefined, gathered?: { hosts: readonly GatheredHost[]; activeRoom: string; presence: Readonly<Record<string, Presence>> }): BotTileItem[] {
  const own = botTilesOf(here ?? []);
  if (!gathered) return own.map((bot) => ({ host: null, here: true, bot }));
  return gathered.hosts.flatMap((host): BotTileItem[] => {
    if (host.room === gathered.activeRoom) return own.map((bot) => ({ host, here: true, bot }));
    const presence = gathered.presence[host.room];
    return presence?.revoked ? [] : (presence?.bots ?? []).map((bot) => ({ host, here: false, bot }));
  });
}

/**
 * The 에이전트 tab's bots, one row of the desktop sidebar's tiles over its list (`BotTileBody`, operator 2026-12-07,
 * mission-135; Doop IU3tK-WzHi ③), more than a row's width moving sideways; a press opens a bot's room, another computer's
 * on that computer as its rows open there. While the row holds bots of two computers or more each tile carries its
 * computer's letters under its name (`computerChip`, the rows' rule); with none, no row, so a computer with Hide Bot off or
 * from before it shows the list alone.
 */
export function BotSection({ tiles, dim }: { tiles: readonly BotTileItem[]; dim: boolean }) {
  const { t } = useInterfaceTranslation();
  const unreadable = usePhone((s) => s.bots?.unreadable === true);
  if (tiles.length === 0) return null;
  const chip = computerChip(tiles.flatMap(({ host }) => (host ? [{ host }] : [])));
  return (
    <section aria-label={t("mobile.bots.title")} className={cn("px-lg pt-sm", dim && "opacity-(--opacity-dimmed)")} aria-busy={dim} data-phone-bot-section={tiles.length}>
      {unreadable ? <p role="status" className="px-sm pb-sm text-body text-muted-foreground" data-phone-bots-unreadable="true">{t("mobile.bots.unreadable")}</p> : null}
      <ul className="flex gap-xxs overflow-x-auto overscroll-x-contain">
        {tiles.map(({ host, here, bot }) => {
          const computer = host ? chip(host) : undefined;
          return (
            <BotTile
              key={`${host?.room ?? ""}|${bot.id}`}
              bot={bot}
              computer={computer}
              room={host && !here ? host.room : undefined}
              onOpen={() => (host && !here ? openAddress(botLink(host, bot.id)) : openBot(bot.id))}
            />
          );
        })}
      </ul>
    </section>
  );
}

/** A bot's tile, the sidebar's at the phone's size: its face with a green dot while a reply is unread, an orange one while its question waits, its name, and its computer's letters while the row mixes computers. */
function BotTile({ bot, computer, room, onOpen }: { bot: BotTileOf; computer: string | undefined; room: string | undefined; onOpen: () => void }) {
  const { t } = useInterfaceTranslation();
  const dot = bot.turn ? "turn" : bot.unread ? "unread" : null;
  const name = dot === "turn" ? t("mobile.bots.turn", { name: bot.name }) : dot === "unread" ? t("mobile.bots.unread", { name: bot.name }) : t("mobile.bots.open", { name: bot.name });
  return (
    <li className="flex shrink-0" data-phone-bot={bot.id} data-phone-bot-host={room} data-phone-bot-dot={dot ?? undefined}>
      <Button variant="ghost" aria-label={computer ? `${name}, ${computer}` : name} className={botTileClass("phone")} onClick={onOpen}>
        <BotTileBody face={<BotFace bot={bot} size="tile" />} name={bot.name} dot={dot}>
          {computer ? <DeviceTag label={computer} computer /> : null}
        </BotTileBody>
      </Button>
    </li>
  );
}

/** A bot's threads: the frame's own with any older ones read on a press, oldest first, each once; its source conversations stand apart (`roomSources`). */
function roomRows(bot: string, rows: readonly PhoneThreadRow[], older: readonly PhoneThreadRow[]): PhoneThreadRow[] {
  const live = rows.filter((row) => row.bot === bot && !row.source);
  const shown = new Set(live.map((row) => row.number));
  return [...older.filter((row) => !shown.has(row.number)), ...live].sort((a, b) => a.number - b.number);
}

/** A bot's source conversations (mission-156, frame ⑨), which its room's list leaves out and its top line opens. */
function roomSources(bot: string, rows: readonly PhoneThreadRow[]): PhoneThreadRow[] {
  return rows.filter((row) => row.bot === bot && row.source);
}

/**
 * The room's top line `다른 곳에서 온 대화 n` (mission-156, Doop frame ⑨): where talk came from outside the room, its
 * hotkey's conversation as the line under it with its dot while an answer waits to be read; a press opens that
 * conversation, the one place it comes from today.
 */
function SourcesLine({ rows, onOpen }: { rows: readonly PhoneThreadRow[]; onOpen: (thread: number) => void }) {
  const { t } = useInterfaceTranslation();
  const first = rows[0];
  if (!first) return null;
  const unread = rows.some((row) => row.unread);
  return (
    <div className="px-lg pt-md" data-phone-bot-sources={rows.length}>
      <Button variant="outline" className="h-auto min-h-(--size-touch-target) w-full justify-start gap-sm rounded-lg px-md py-sm text-left" aria-label={t("ask.overview.open", { name: t("ask.source.hotkey") })} onClick={() => onOpen(first.number)}>
        <KeyboardIcon aria-hidden="true" className="size-(--size-icon) shrink-0 text-muted-foreground" />
        <span className="flex min-w-0 flex-1 flex-col">
          <span className="truncate text-body font-semibold text-foreground">{t("ask.overview.title", { count: rows.length })}</span>
          <span className="truncate text-caption text-muted-foreground">{`${t("ask.source.hotkey")} · ${first.title}`}</span>
        </span>
        {unread ? <span aria-hidden="true" className="size-(--size-rail-dot) shrink-0 rounded-full bg-success" data-phone-bot-sources-new="true" /> : null}
        <ChevronRightIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0 text-muted-foreground" />
      </Button>
    </div>
  );
}

const ROOM_REFRESH_RETRY_MS = 350;

/** A bot's room (Doop P2, P4; operator 2026-12-07): its face, name and counts at the top, then the desktop's own list of its
 * threads (`DeskThreadList`) at the phone's size, oldest first and opened at the newest (`useConversationFoot`), and a box
 * for a new post. */
export function BotRoom({ bot }: { bot: PhoneBot }) {
  const { t } = useInterfaceTranslation();
  const frameRows = usePhone((s) => s.bots?.rows);
  const older = usePhone((s) => (s.botRoomOlder?.bot === bot.id ? s.botRoomOlder : null));
  const connected = usePhone((s) => s.connected);
  const unreachable = usePhone((s) => s.unreachable);
  const room = usePhone((s) => s.room);
  const dim = unreachable && !connected;
  const box = useBotBar({ bot });
  const postBox = useMemo(() => ({ kind: "post" as const, bot: bot.id }), [bot.id]);
  const phoneRows = useMemo(() => roomRows(bot.id, frameRows ?? [], older?.rows ?? []), [bot.id, frameRows, older?.rows]);
  const rows = useMemo(() => phoneRows.map(deskRowOf), [phoneRows]);
  const sources = useMemo(() => roomSources(bot.id, frameRows ?? []), [bot.id, frameRows]);
  const prs = usePhone((s) => s.prs?.items ?? null);
  // Each bar's PR mark, as the thread's own head draws it (`BotThread`): what its sessions made that the phone's PR list
  // holds, a press opening that pull request's page.
  const pulls = useMemo<RowPulls>(() => {
    const held = new Map(phoneRows.map((row) => [row.number, (row.made?.pulls ?? []).filter((pull) => prs?.some((pr) => pr.url === pull.url))]));
    return {
      of: (row) => held.get(row.number) ?? NO_PULLS,
      onOpen: (pull) => {
        const pr = prs?.find((one) => one.url === pull.url);
        if (!pr) throw new Error(`pull request ${pull.url} is not one the phone holds`);
        openPrPage(pr.key);
      },
    };
  }, [phoneRows, prs]);
  const more = older ? older.more : bot.more;
  // A bot none of whose threads the frame carries reads its newest ones itself, so its room is never an empty page with more.
  const unread = rows.length === 0 && more && !older && connected;
  useEffect(() => {
    if (unread) readOlderRows(bot.id);
  }, [unread, bot.id]);
  const cachedRev = older?.rowsRev;
  const cacheCursor = older?.cursor;
  const cacheReading = older?.reading;
  const refreshFailed = older?.refreshFailed === true;
  const retried = useRef<{ bot: string; rev: number } | null>(null);
  const rev = bot.rows_rev;
  useEffect(() => {
    if (!connected || cachedRev === rev) {
      retried.current = null;
      return;
    }
    if (rev === undefined || cachedRev === undefined || cacheCursor === null || cacheReading) return;
    if (!refreshFailed) return refreshRoomRows(bot.id, rev);
    if (retried.current?.bot === bot.id && retried.current.rev === rev) return;
    const timer = window.setTimeout(() => {
      retried.current = { bot: bot.id, rev };
      refreshRoomRows(bot.id, rev);
    }, ROOM_REFRESH_RETRY_MS);
    return () => window.clearTimeout(timer);
  }, [connected, bot.id, rev, cachedRev, cacheCursor, cacheReading, refreshFailed]);
  const scroller = useRef<HTMLDivElement>(null);
  // The desktop room's foot: the newest thread in sight when the room opens, and the place kept when it is left.
  useConversationFoot(scroller, `phone:${room ?? ""}:threads:${bot.id}`, true);
  const face = useMemo(() => ({ default: bot.default, name: bot.name, look: bot.look, photo: null }), [bot.default, bot.name, bot.look]);
  const counts = [bot.counts.active > 0 ? t("desk.head.active", { count: bot.counts.active }) : null, bot.counts.asking > 0 ? t("desk.head.asking", { count: bot.counts.asking }) : null].filter(Boolean).join(" · ");
  return (
    <main className="flex h-full flex-col" data-phone-bot-room={bot.id}>
      <PageHead back={{ label: t("common.back"), onClick: () => goBack(closeBot), tag: "bots" }} lead={<BotFace bot={bot} size="head" />} title={bot.name} line={counts || null} />
      <ConnectionLine dim={dim} waiting={false} />
      <div ref={scroller} className={cn("min-h-0 flex-1 overflow-auto overscroll-contain", dim && "opacity-(--opacity-dimmed)")} aria-busy={dim}>
        {refreshFailed && rev !== undefined ? (
          <div className="flex items-center gap-sm px-xl pt-lg" role="status">
            <span className="text-caption text-warning">{t("desk.list.readFailed")}</span>
            <Button variant="outline" size="sm" className="min-h-(--size-touch-target)" disabled={!connected} data-phone-bot-room-retry onClick={() => refreshRoomRows(bot.id, rev)}>{t("common.retry")}</Button>
          </div>
        ) : null}
        <SourcesLine rows={sources} onOpen={(thread) => openThread(bot.id, thread)} />
        {rows.length === 0 && older?.reading ? (
          <p role="status" className="px-xl py-lg text-body text-muted-foreground" data-phone-bot-room-reading="true">{t("mobile.bots.reading")}</p>
        ) : (
          <DeskThreadList
            size="phone"
            rows={rows}
            more={more}
            loading={older?.reading === true || !connected}
            failure={older?.failed ? { kind: "read" } : null}
            open={null}
            jobs={NO_JOBS}
            bot={face}
            // The desktop's empty room: what to hand the bot, over four examples a press posts, or puts in the box while it
            // cannot send yet, as the desktop's does. A phone's post names no project yet, so it offers the first tasks
            // that need none.
            empty={<div className="flex py-xl"><DeskEmpty bot={face} project={false} onExample={(text) => (connected && box.sends ? sendBot(postBox, text) : setBotDraft(boxKey(postBox), text))} /></div>}
            pulls={pulls}
            onMore={() => readOlderRows(bot.id)}
            onOpen={(thread) => openThread(bot.id, thread)}
          />
        )}
      </div>
      <BotBoxComposer box={postBox} placeholder={t("mobile.bots.ask", { name: bot.name })} label={t("mobile.bots.askLabel", { name: bot.name })} bar={box.bar} pickFirst={box.pickFirst} sends={box.sends} />
    </main>
  );
}

const NO_JOBS: Readonly<Record<string, never>> = {};

/** A thread's last reply as its row's one line: Hide AI's line about it or its words, or the letter it handed; none for a reply that only started a session. */
function threadLine(row: PhoneThreadRow, t: TFunction<"translation">): string | null {
  if (!row.line) return null;
  return row.line.kind === "text" ? mentionWords(row.line.text) : t("desk.list.handed", { name: row.line.name, line: row.line.line });
}

/**
 * A Hide Bot thread's question as a line (Doop P5, B37): its bot's face and what it asks, the thread's first post as its title; a press
 * opens the thread with its card in sight (`onOpen`, another computer's on that computer). One the operator read and left (`rest`)
 * rests in 쉬는 중 as the desktop's 태스크 list rests it: the turn mark read and its words quiet. A session the bot started has no row
 * of its own here (B20), and the line wears the chip of each mission its thread stands for (mission-147). `computer` is the gathered
 * view's: the name of the computer the bot runs on, drawn under the line.
 */
export function BotAskRow({ ask, bot, missions, rest = false, computer, room, onMission, onOpen }: { ask: PhoneBotAsk; bot: BotFaceOf; /** The missions its thread's row stands for (mission-147). */ missions?: readonly string[]; rest?: boolean; computer?: string; /** Another computer's, in the gathered view, and how one of its missions opens there. */ room?: string; onMission?: (mission: string) => void; onOpen: () => void }) {
  const { t } = useInterfaceTranslation();
  const since = useElapsed(ask.since_unix_ms);
  return (
    <li className="relative" data-phone-bot-ask={ask.id} data-phone-bot-ask-rest={rest ? "true" : undefined}>
      <RowOverlayButton aria-label={`${ask.title} · ${bot.name} · ${deskAskLine(ask, t)}${computer ? `, ${computer}` : ""}`} hover={false} className="active:bg-accent" onClick={onOpen} />
      {/* The desktop's line of a bot (`SidebarDeskAskRow`), on its row part: the turn mark and the bot's face, the thread's
          title and time, what it asks, and in the gathered view the computer's letters; no line names the bot, whose face says it. */}
      <div className="pointer-events-none relative flex">
        <SessionRowBody
          size="phone"
          mark={<><StatusMark mark="turn" read={rest} /><BotFace bot={bot} size="mark" /></>}
          head={<>
            <span className="min-w-0 flex-1 truncate text-title font-medium text-foreground">{ask.title}</span>
            <RowMissionChips ids={missions} room={room} onMission={onMission} />
            {since ? <span className="shrink-0 font-mono text-body text-muted-foreground">{since}</span> : null}
          </>}
          detail={<span className={cn("min-w-0 truncate", rest ? QUIET_LINE_TONE : "text-warning")} data-phone-bot-ask-line={ask.ask.kind}>{deskAskLine(ask, t)}</span>}
          foot={computer ? <DeviceTag label={computer} computer /> : null}
        />
      </div>
    </li>
  );
}

/**
 * The missions a thread's row stands for, each with whether it waits on the operator, from the computer the row came from: the open
 * computer's frames, or in the gathered view another computer's (`room`, `OtherRowMissions`), whose mission ids are its own.
 */
function useRowMissions(ids: readonly string[] | undefined, room: string | undefined): { mission: PhoneMission; turn: boolean }[] {
  const own = usePhone((s) => s.missions);
  const ownNotices = usePhone((s) => s.notices);
  const other = useContext(OtherRowMissions)[room ?? ""];
  const missions = room ? other?.missions ?? null : own;
  const notices = room ? other?.notices ?? null : ownNotices;
  return useMemo(() => (ids ?? []).flatMap((id) => {
    const mission = missions?.find((one) => one.id === id);
    return mission ? [{ mission, turn: notices ? missionListed(notices, id) : false }] : [];
  }), [ids, missions, notices]);
}

/**
 * The chips of the missions a thread's row stands for (mission-147), as a Conductor's row wore them, edged in the warning colour while
 * one waits on the operator; each opens its mission's page, another computer's on that computer (`onMission`).
 */
function RowMissionChips({ ids, room, onMission }: { ids: readonly string[] | undefined; room?: string; onMission?: (mission: string) => void }) {
  const missions = useRowMissions(ids, room);
  return missions.map(({ mission, turn }) => <MissionRowChip key={mission.id} mission={mission} turn={turn} edge onOpen={onMission ?? openMission} />);
}

/**
 * A Hide Bot thread's own row, as the desktop's `SidebarDeskThreadRow` draws it: in 읽을 것 its finished reply to read, one
 * line per thread (mission-132 bot-reads), or in 작업 중 the thread at work (`work`), for itself and the sessions it started,
 * which have no row of their own (operator decision 2026-12-11). The thread's own mark (`ThreadMark`) beside its bot's
 * face, `#N` and its first post with the time its reply came or it last moved, and the reply's one line while it is to
 * read; a press opens the thread, which reads a reply and takes a line to read away. It wears the chip of each mission it
 * stands for (`missions`, mission-147), whose sessions have no row of their own, as the desktop's row does; the thread's head
 * draws the chips that open them. `computer` is the gathered view's.
 */
export function BotReadRow({ row, bot, work = false, computer, room, onMission, onOpen }: { row: PhoneThreadRow; bot: BotFaceOf; work?: boolean; computer?: string; /** Another computer's, in the gathered view, and how one of its missions opens there. */ room?: string; onMission?: (mission: string) => void; onOpen: () => void }) {
  const { t } = useInterfaceTranslation();
  const since = useElapsed(work ? row.moved_at_unix_ms ?? row.last_at_unix_ms : deskReadSince(row));
  const reply = work ? null : threadLine(row, t);
  const title = `#${row.number} ${row.title}`;
  return (
    <li className="relative" {...{ [work ? "data-phone-bot-work" : "data-phone-bot-read"]: row.number }}>
      <RowOverlayButton aria-label={[title, bot.name, work ? threadWorkWords(row, t) : reply, computer].filter(Boolean).join(", ")} hover={false} className="active:bg-accent" onClick={onOpen} />
      <div className="pointer-events-none relative flex">
        <SessionRowBody
          size="phone"
          mark={<><ThreadMark row={row} /><BotFace bot={bot} size="mark" /></>}
          head={<>
            <span className="min-w-0 flex-1 truncate text-title font-medium text-foreground">{title}</span>
            <RowMissionChips ids={row.missions} room={room} onMission={onMission} />
            {since ? <span className="shrink-0 font-mono text-body text-muted-foreground">{since}</span> : null}
          </>}
          detail={reply ? <span className="min-w-0 truncate text-foreground" data-phone-bot-read-line="true">{reply}</span> : null}
          foot={computer ? <DeviceTag label={computer} computer /> : null}
        />
      </div>
    </li>
  );
}
