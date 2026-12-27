// The phone's bots (PRD Hide Bot 2 B35-B37, B40; Doop P1, P2, P4, P5): the
// 에이전트 tab's bot section, the bots as tiles with their dots above the agent
// rows as the desktop sidebar's bots stand above its task list (mission-131,
// operator decision 2026-12-06), and the bot rows of 내 차례. A press opens the
// bot's room (`BotRoom.tsx`). No `+` (D-38): bots are made on the desktop, and a question is counted in 내 차례
// only. Everything drawn is the core's (`bots` frame); the words are the
// desktop's.

import type { TFunction } from "i18next";
import { openAddress } from "./connection";
import { mentionWords } from "../desk";
import { useContext, useMemo } from "react";
import { useElapsed } from "../components/elapsed";
import { QUIET_LINE_TONE } from "../agentRow";
import { motionKey } from "../components/list-motion";
import { SessionRowBody } from "../components/session-row";
import { StatusMark } from "../components/status-mark";
import { BotTileBody, botTileClass } from "../components/sidebar-bots";
import { ThreadMark } from "../components/desk/thread-mark";
import { Button } from "../components/ui/button";
import { RowOverlayButton } from "../components/ui/row-button";
import { useInterfaceTranslation } from "../i18n/translator";
import { cn } from "../lib/utils";
import { AskPlace } from "../components/desk/bot-talk";
import { askBotLine, deskAskLine, deskReadSince } from "../ownAsks";
import { threadRowName, threadWorkWords } from "../deskThreads";
import { BotFace, ThreadBotFace } from "./BotFace";
import { botTilesOf, computerChip, type BotFaceOf, type BotTileOf, type GatheredHost } from "./gather";
import { DeviceTag, MissionRowChip } from "./parts";
import { OtherComputers } from "./rowMissions";
import { missionListed } from "../notices";
import { botLink } from "./hosts";
import type { Presence } from "./presence";
import type { PhoneBot, PhoneBotAsk, PhoneMission, PhoneThreadRow } from "./protocol";
import { openBot, openMission, usePhone } from "./store";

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
      {unreadable ? <p role="status" className="px-sm pt-xs pb-sm text-body text-muted-foreground" data-phone-bots-unreadable="true">{t("mobile.bots.unreadable")}</p> : null}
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
        <BotTileBody face={<BotFace bot={bot} size="tile" />} name={bot.name} dot={dot} size="phone">
          {computer ? <DeviceTag label={computer} computer /> : null}
        </BotTileBody>
      </Button>
    </li>
  );
}

/** A thread's last reply as its row's one line: Hide AI's line about it or its words, or the letter it handed; none for a reply that only started a session. */
export function threadLine(row: PhoneThreadRow, t: TFunction<"translation">): string | null {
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
    <li className="relative" data-motion-key={motionKey("thread", room ?? "", ask.thread)} data-phone-bot-ask={ask.id} data-phone-bot-ask-rest={rest ? "true" : undefined}>
      <RowOverlayButton aria-label={`${ask.title} · ${askBotLine(ask, bot, t)}${computer ? `, ${computer}` : ""}`} hover={false} onClick={onOpen} />
      {/* The desktop's line of a bot (`SidebarDeskAskRow`), on its row part: the turn mark and the bot's face, the thread's
          title and time, what it asks, and in the gathered view the computer's letters; no line names the bot, whose face says it. */}
      <div className="pointer-events-none relative flex">
        <SessionRowBody
          size="phone"
          mark={<><StatusMark mark="turn" read={rest} /><ThreadBotFace thread={ask.thread} bot={bot} /></>}
          head={<>
            <span className="min-w-0 flex-1 truncate text-title font-medium text-foreground">{ask.title}</span>
            <RowMissionChips ids={missions} room={room} onMission={onMission} />
            {since ? <span className="shrink-0 font-mono text-body text-muted-foreground">{since}</span> : null}
          </>}
          detail={<span className={cn("min-w-0 truncate", rest ? QUIET_LINE_TONE : "text-warning")} data-phone-bot-ask-line={ask.ask.kind}>{deskAskLine(ask, t)}</span>}
          foot={computer || ask.device_bot ? <>{computer ? <DeviceTag label={computer} computer /> : null}{ask.device_bot ? <AskPlace bot={ask.device_bot} /> : null}</> : null}
        />
      </div>
    </li>
  );
}

/**
 * The missions a thread's row stands for, each with whether it waits on the operator, from the computer the row came from: the open
 * computer's frames, or in the gathered view another computer's (`room`, `OtherComputers`), whose mission ids are its own.
 */
function useRowMissions(ids: readonly string[] | undefined, room: string | undefined): { mission: PhoneMission; turn: boolean }[] {
  const own = usePhone((s) => s.missions);
  const ownNotices = usePhone((s) => s.notices);
  const other = useContext(OtherComputers)[room ?? ""];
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
  const title = threadRowName(row);
  return (
    <li className="relative" data-motion-key={motionKey("thread", room ?? "", row.number)} {...{ [work ? "data-phone-bot-work" : "data-phone-bot-read"]: row.number }}>
      <RowOverlayButton aria-label={[title, bot.name, work ? threadWorkWords(row, t) : reply, computer].filter(Boolean).join(", ")} hover={false} onClick={onOpen} />
      <div className="pointer-events-none relative flex">
        <SessionRowBody
          size="phone"
          mark={<><ThreadMark row={row} /><ThreadBotFace thread={row.number} bot={bot} /></>}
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
