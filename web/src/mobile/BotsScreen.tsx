// The phone's bots (PRD Hide Bot 2 B35-B37, B40; Doop P1, P2, P4, P5): the
// 에이전트 tab's bot section, the bots as tiles with their dots above the agent
// rows as the desktop sidebar's bots stand above its task list (mission-131,
// operator decision 2026-12-06), a bot's room with its threads oldest first
// under their day and a box for a new post, and the bot rows of 내 차례. No `+`
// (D-38): bots are made on the desktop, and a question is counted in 내 차례
// only. Everything drawn is the core's (`bots` frame); the words are the
// desktop's.

import type { TFunction } from "i18next";
import { goBack, openAddress } from "./connection";
import { mentionWords } from "../desk";
import { Fragment, useEffect, useRef } from "react";
import { AgentMark } from "../AgentMark";
import { agentProductName } from "../agentAdapters";
import { useElapsed } from "../components/elapsed";
import { QUIET_LINE_TONE } from "../agentRow";
import { SessionRowBody } from "../components/session-row";
import { StatusMark } from "../components/status-mark";
import { BotFaceWithDot } from "../components/bot-mark";
import { AuthorFace, AuthorName, namedAuthor } from "../components/desk/post-author";
import { AgoWords } from "../components/desk/thread-clock";
import { Button } from "../components/ui/button";
import { RowOverlayButton } from "../components/ui/row-button";
import { THREAD_STATE, sameDay, threadStateWord } from "../deskThreads";
import { formatDateTime } from "../i18n/format";
import { requireInterfaceLanguage } from "../i18n/locale";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { deskAskLine } from "../ownAsks";
import { BotFace } from "./BotFace";
import { BotBoxComposer } from "./BotBox";
import { botTilesOf, computerChip, type BotFaceOf, type BotTileOf, type GatheredHost } from "./gather";
import { DeviceTag } from "./parts";
import { readOlderRows, refreshRoomRows } from "./botThreads";
import { botLink } from "./hosts";
import { ConnectionLine } from "./OfflineText";
import { PageHead, SectionHead } from "./layout";
import type { Presence } from "./presence";
import type { PhoneBot, PhoneBotAsk, PhoneThreadRow } from "./protocol";
import { closeBot, openBot, openThread, usePhone } from "./store";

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
 * The 에이전트 tab's bot section (mission-131, Doop `폰 에이전트 탭 = 봇 + 에이전트` ②): `봇 N` as the list's own section heads read,
 * then each bot's tile, a press opening its room, another computer's on that computer as its rows open there. While the section
 * holds bots of two computers or more each tile carries its computer's letters under its name (`computerChip`, the rows' rule);
 * with none, no section, so a computer with Hide Bot off or from before it shows the agent rows alone.
 */
export function BotSection({ tiles, dim }: { tiles: readonly BotTileItem[]; dim: boolean }) {
  const { t } = useInterfaceTranslation();
  const unreadable = usePhone((s) => s.bots?.unreadable === true);
  if (tiles.length === 0) return null;
  const chip = computerChip(tiles.flatMap(({ host }) => (host ? [{ host }] : [])));
  return (
    <section className={cn("px-xl pt-lg", dim && "opacity-(--opacity-dimmed)")} aria-busy={dim} data-phone-bot-section={tiles.length}>
      <SectionHead title={t("mobile.bots.title")} count={tiles.length} />
      {unreadable ? <p role="status" className="pb-sm text-body text-muted-foreground" data-phone-bots-unreadable="true">{t("mobile.bots.unreadable")}</p> : null}
      <ul className="grid grid-cols-[repeat(auto-fill,minmax(var(--size-bot-tile-min),1fr))] gap-x-md gap-y-lg pt-xs">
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

/** A bot's tile (Doop P1): its face with a green dot while a reply is unread, an orange one while its question waits, its name, and its computer's letters while the section mixes computers. */
function BotTile({ bot, computer, room, onOpen }: { bot: BotTileOf; computer: string | undefined; room: string | undefined; onOpen: () => void }) {
  const { t } = useInterfaceTranslation();
  const dot = bot.turn ? "turn" : bot.unread ? "unread" : null;
  const name = dot === "turn" ? t("mobile.bots.turn", { name: bot.name }) : dot === "unread" ? t("mobile.bots.unread", { name: bot.name }) : t("mobile.bots.open", { name: bot.name });
  return (
    <li className="relative flex min-w-0 flex-col items-center gap-sm" data-phone-bot={bot.id} data-phone-bot-host={room} data-phone-bot-dot={dot ?? undefined}>
      <RowOverlayButton aria-label={computer ? `${name}, ${computer}` : name} hover={false} className="rounded-xl active:bg-accent" onClick={onOpen} />
      <BotFaceWithDot face={<BotFace bot={bot} size="tile" />} badge={dot ? { dot } : null} className="pointer-events-none" />
      <span className="pointer-events-none flex max-w-full flex-col items-center gap-xxs">
        <span className="line-clamp-2 max-w-full break-keep text-center text-micro font-medium text-foreground wrap-anywhere">{bot.name}</span>
        {computer ? <DeviceTag label={computer} computer /> : null}
      </span>
    </li>
  );
}

/** A bot's threads: the frame's own with any older ones read on a press, oldest first, each once. */
function roomRows(bot: string, rows: readonly PhoneThreadRow[], older: readonly PhoneThreadRow[]): PhoneThreadRow[] {
  const live = rows.filter((row) => row.bot === bot);
  const shown = new Set(live.map((row) => row.number));
  return [...older.filter((row) => !shown.has(row.number)), ...live].sort((a, b) => a.number - b.number);
}

const ROOM_REFRESH_RETRY_MS = 350;

/** A bot's room (Doop P2, P4): its face, name and counts at the top, its threads oldest first, and a box for a new post. */
export function BotRoom({ bot }: { bot: PhoneBot }) {
  const { t } = useInterfaceTranslation();
  const frameRows = usePhone((s) => s.bots?.rows);
  const older = usePhone((s) => (s.botRoomOlder?.bot === bot.id ? s.botRoomOlder : null));
  const connected = usePhone((s) => s.connected);
  const unreachable = usePhone((s) => s.unreachable);
  const dim = unreachable && !connected;
  const rows = roomRows(bot.id, frameRows ?? [], older?.rows ?? []);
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
  const counts = [bot.counts.active > 0 ? t("desk.head.active", { count: bot.counts.active }) : null, bot.counts.asking > 0 ? t("desk.head.asking", { count: bot.counts.asking }) : null].filter(Boolean).join(" · ");
  return (
    <main className="flex h-full flex-col" data-phone-bot-room={bot.id}>
      <PageHead back={{ label: t("common.back"), onClick: () => goBack(closeBot), tag: "bots" }} lead={<BotFace bot={bot} size="head" />} title={bot.name} line={counts || null} />
      <ConnectionLine dim={dim} waiting={false} />
      <div className={cn("min-h-0 flex-1 overflow-auto overscroll-contain pb-md", dim && "opacity-(--opacity-dimmed)")} aria-busy={dim}>
        {refreshFailed && rev !== undefined ? (
          <div className="flex items-center gap-sm px-xl pt-lg" role="status">
            <span className="text-caption text-warning">{t("desk.list.readFailed")}</span>
            <Button variant="outline" size="sm" disabled={!connected} data-phone-bot-room-retry onClick={() => refreshRoomRows(bot.id, rev)}>{t("common.retry")}</Button>
          </div>
        ) : null}
        {rows.length === 0 && older?.reading ? (
          <p role="status" className="px-xl py-lg text-body text-muted-foreground" data-phone-bot-room-reading="true">{t("mobile.bots.reading")}</p>
        ) : more ? (
          <div className="flex flex-col items-center gap-xs px-xl pt-lg">
            <Button variant="outline" size="sm" className="min-h-(--size-touch-target) rounded-full" disabled={older?.reading === true || !connected} data-phone-bot-more="true" onClick={() => readOlderRows(bot.id)}>{t("desk.list.more")}</Button>
            {older?.failed ? <p className="text-caption text-warning" data-phone-bot-more-failed="true">{t("desk.list.readFailed")}</p> : null}
          </div>
        ) : null}
        {rows.length === 0 && !more ? (
          <div className="flex flex-col gap-xs px-xl py-xxl text-center" data-phone-bot-room-empty="true">
            <p className="text-title text-muted-foreground">{t("mobile.bots.empty")}</p>
            <p className="text-body text-subtle-foreground">{t("mobile.bots.emptyHint", { name: bot.name })}</p>
          </div>
        ) : null}
        {rows.map((row, index) => (
          <Fragment key={row.number}>
            {index === 0 || !sameDay(rows[index - 1]!.at_unix_ms, row.at_unix_ms) ? <DayCaption at={row.at_unix_ms} /> : null}
            <ThreadRow bot={bot} row={row} onOpen={() => openThread(bot.id, row.number)} />
          </Fragment>
        ))}
      </div>
      <BotBoxComposer box={{ kind: "post", bot: bot.id }} placeholder={t("mobile.bots.ask", { name: bot.name })} label={t("mobile.bots.askLabel", { name: bot.name })} chip={<ModelChip bot={bot} />} />
    </main>
  );
}

/** The agent and model the bot's next post goes on (Doop P4), read only: they are changed on the desktop. */
function ModelChip({ bot }: { bot: PhoneBot }) {
  const { t } = useInterfaceTranslation();
  if (!bot.agent && !bot.model) return null;
  const words = [bot.model ?? (bot.agent ? agentProductName(bot.agent) : null), bot.effort].filter(Boolean).join(" · ");
  return (
    <span className="inline-flex min-h-(--size-touch-target) max-w-full items-center gap-sm self-start rounded-full bg-secondary px-md text-body text-foreground" title={t("mobile.bots.modelHint")} data-phone-bot-model={words}>
      {bot.agent ? <AgentMark kind={bot.agent} className="size-(--size-icon-lg)" /> : null}
      <span className="min-w-0 truncate">{words}</span>
    </span>
  );
}

/** A thread's last reply as its row's one line: Hide AI's line about it or its words, or the letter it handed; none for a reply that only started a session. */
function threadLine(row: PhoneThreadRow, t: TFunction<"translation">): string | null {
  if (!row.line) return null;
  return row.line.kind === "text" ? mentionWords(row.line.text) : t("desk.list.handed", { name: row.line.name, line: row.line.line });
}

/** One day's caption over its first thread, the newest day `오늘`. */
function DayCaption({ at }: { at: number }) {
  const { t, i18n } = useInterfaceTranslation();
  const today = sameDay(at, Date.now());
  return (
    <div className="flex items-center gap-md px-xl pt-md pb-xs text-micro text-muted-foreground" data-phone-bot-day="true">
      <span className="shrink-0">{today ? t("desk.list.today") : formatDateTime(requireInterfaceLanguage(i18n.language), at, { month: "long", day: "numeric" })}</span>
      <span aria-hidden="true" className="h-px flex-1 bg-border" />
    </div>
  );
}

/**
 * One thread (Doop P2), as the desktop's center list draws it: who wrote it and when, its first post (bold while a reply is
 * unread), the thread's one status mark, the core's (green while a finished reply is unread, orange while it asks), the
 * bot's face with its agent badge, the reply count and time, and its preview or the state's word.
 */
function ThreadRow({ bot, row, onOpen }: { bot: PhoneBot; row: PhoneThreadRow; onOpen: () => void }) {
  const { t, i18n } = useInterfaceTranslation();
  const hasReplies = row.replies > 0;
  const showReplyDetails = hasReplies && row.state !== "waiting";
  const replyAt = showReplyDetails ? row.last_reply_at_unix_ms : undefined;
  const stopped = row.state === "stopped";
  const line = threadLine(row, t) ?? (row.state === "done" || stopped ? null : threadStateWord(row.state, row.wait, t));
  return (
    <div className="relative grid grid-cols-[var(--size-icon-button-standard)_1fr] gap-md px-xl py-md" data-phone-thread-row={row.number}>
      <RowOverlayButton aria-label={row.title} hover={false} className="active:bg-accent" onClick={onOpen} />
      <AuthorFace author={namedAuthor(row)} size="tile" className="pointer-events-none relative" />
      <div className="pointer-events-none relative flex min-w-0 flex-col">
        <div className="flex items-baseline gap-sm">
          <b className="min-w-0 truncate text-micro font-semibold text-foreground" data-phone-thread-author={namedAuthor(row)?.kind ?? "operator"} data-phone-thread-automation={row.automation !== undefined ? "true" : undefined}><AuthorName author={namedAuthor(row)} /></b>
          <span className="shrink-0 text-micro text-muted-foreground">{formatDateTime(requireInterfaceLanguage(i18n.language), row.at_unix_ms, { hour: "2-digit", minute: "2-digit", hour12: false })}</span>
        </div>
        <p className={cn("mt-xxs line-clamp-2 min-w-0 break-keep text-body text-foreground wrap-anywhere", row.unread && "font-semibold")}>{row.title}</p>
        {row.files > 0 ? <p className="mt-xxs text-micro text-muted-foreground">{t("desk.list.files", { count: row.files })}</p> : null}
        {line || hasReplies ? (
          <p className="mt-xs flex min-w-0 items-center gap-xs text-micro text-muted-foreground" data-phone-thread-line={row.line?.kind ?? "state"}>
            <StatusMark mark={row.mark} read={row.mark_read} data-phone-thread-state={row.state} />
            <BotFaceWithDot face={<BotFace bot={bot} size="bar" />} size="reply" agent={showReplyDetails ? row.agent : null} badge={null} />
            {hasReplies ? (
              <span className="flex shrink-0 items-center gap-xxs">
                <span className="font-semibold text-subtle-foreground" data-phone-thread-replies={row.replies}>{t("desk.list.replies", { count: row.replies })}</span>
                {replyAt != null ? <><span aria-hidden="true">·</span><AgoWords at={replyAt} /></> : null}
              </span>
            ) : null}
            {line ? <span className="min-w-0 truncate">{line}</span> : null}
          </p>
        ) : null}
        {stopped || row.sessions > 0 ? (
          <div className="mt-sm flex min-w-0 items-center gap-md text-micro text-muted-foreground">
            {stopped ? <span className={cn("font-medium", THREAD_STATE.stopped.tone)}>{threadStateWord("stopped", null, t)}</span> : null}
            {row.sessions > 0 ? <span data-phone-thread-sessions={row.sessions}>{t("desk.list.sessions", { count: row.sessions })}</span> : null}
          </div>
        ) : null}
      </div>
    </div>
  );
}

/**
 * A Hide Bot thread's question as a line (Doop P5, B37): its bot's face and what it asks, the thread's first post as its title; a press
 * opens the thread with its card in sight (`onOpen`, another computer's on that computer). One the operator read and left (`rest`)
 * rests in 쉬는 중 as the desktop's 태스크 list rests it: the turn mark read and its words quiet. A session the bot started has no row
 * of its own here (B20). `computer` is the gathered view's: the name of the computer the bot runs on, drawn under the line.
 */
export function BotAskRow({ ask, bot, rest = false, computer, onOpen }: { ask: PhoneBotAsk; bot: BotFaceOf; rest?: boolean; computer?: string; onOpen: () => void }) {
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
 * A Hide Bot thread's finished reply to read, one line per thread in 읽을 것 (mission-132 bot-reads), as the desktop's
 * `SidebarDeskReadRow` draws it: the done mark beside its bot's face, `#N` and its first post with the time its reply came, and the
 * reply's one line; a press opens the thread, which reads it, and the line leaves. `computer` is the gathered view's.
 */
export function BotReadRow({ row, bot, computer, onOpen }: { row: PhoneThreadRow; bot: BotFaceOf; computer?: string; onOpen: () => void }) {
  const { t } = useInterfaceTranslation();
  const since = useElapsed(row.last_reply_at_unix_ms ?? row.last_at_unix_ms);
  const reply = threadLine(row, t);
  const title = `#${row.number} ${row.title}`;
  return (
    <li className="relative" data-phone-bot-read={row.number}>
      <RowOverlayButton aria-label={[title, bot.name, reply, computer].filter(Boolean).join(", ")} hover={false} className="active:bg-accent" onClick={onOpen} />
      <div className="pointer-events-none relative flex">
        <SessionRowBody
          size="phone"
          mark={<><StatusMark mark="done" /><BotFace bot={bot} size="mark" /></>}
          head={<>
            <span className="min-w-0 flex-1 truncate text-title font-medium text-foreground">{title}</span>
            {since ? <span className="shrink-0 font-mono text-body text-muted-foreground">{since}</span> : null}
          </>}
          detail={reply ? <span className="min-w-0 truncate text-foreground" data-phone-bot-read-line="true">{reply}</span> : null}
          foot={computer ? <DeviceTag label={computer} computer /> : null}
        />
      </div>
    </li>
  );
}
