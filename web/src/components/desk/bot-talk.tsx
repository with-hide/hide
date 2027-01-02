// What a thread shows of bots talking to bots (PRD bot-to-bot-talk 3, 4; Doop frames 3, 5, 7): the bar over its messages
// (`받으면 끝` and `주고받기 n / N`), the line over a guest's first answer, the line under the conclusion that went back,
// and what its conversation reads of every bot taking part. The words are `botTalk.ts`'s; the desktop and the phone draw
// these same parts.

import { CornerDownLeftIcon } from "lucide-react";
import { createContext, useContext, useMemo } from "react";
import { backTo, messageTags, otherBots, talkStarter, type BotNames, type MessageTag } from "../../botTalk";
import { callDeskThreads } from "../../deskThreadCall";
import { useInterfaceTranslation } from "../../i18n/client";
import { withParticle } from "../../i18n/particle";
import { cn } from "../../lib/utils";
import { deviceLine, placedName, withDeviceBots, type DeviceRow, type TalkBotFace } from "../../deviceBots";
import type { DeskDeviceBot, DeskItem, DeskThreadRow, DeskThreadTalk } from "../../snapshot";
import { useShellStore } from "../../store";
import { BotFace, type DeskBotFaceOf } from "../bot-mark";
import { RuleLine } from "../conversation/rule-line";
import { StatusMark } from "../status-mark";
import { HIDE_FACE, rowBot } from "../../deskBots";
import { calledThread } from "../../calledAnswers";

const NO_BOTS: readonly TalkBotFace[] = [];

/** This window's bots, and the ones of the devices it opens after them. */
function useWindowBots(): readonly TalkBotFace[] {
  const own = useShellStore((s) => s.desk?.bots ?? NO_BOTS);
  const devices = useShellStore((s) => s.desk?.device_bots);
  return useMemo(() => withDeviceBots(own, devices), [own, devices]);
}

/**
 * Where a thread's lines, rows and head read the bots, a hook over one store: the window's, or the phone's,
 * which its screens provide. Read it through `useTalkBots`.
 */
export const TalkBots = createContext<{ useBots: () => readonly TalkBotFace[] }>({ useBots: useWindowBots });

/**
 * The bots a screen finds one in by its id: this machine's, the ones of other devices thread `row` names, which it keeps
 * once they left, and the ones of the devices this machine opens (PRD bot-other-device).
 */
export function useTalkBots(row?: DeviceRow | null): readonly TalkBotFace[] {
  const bots = useContext(TalkBots).useBots();
  const named = row?.device_bots;
  // A thread's own word on a bot stands before the menu's: it says whether that bot's seat there is reached.
  return useMemo(() => (named?.length ? withDeviceBots(bots.filter((bot) => !named.some((one) => one.id === bot.id)), named) : bots), [bots, named]);
}

const NO_WORDS: readonly string[] = [];

/** The bots' names whose `@` a conversation's words draw in the accent, while the core lets a person call a bot (`on`); none otherwise. */
export function useBotWords(on: boolean, row?: DeviceRow | null): readonly string[] {
  const bots = useTalkBots(row);
  return useMemo(() => (on ? bots.map((bot) => bot.name) : NO_WORDS), [on, bots]);
}

/** The bots' names, Hide's own for one no longer held; `placed` names a bot of another device by its device too (`맥미니의 빌드`), as a list and a head say it. */
export function useTalkNames(row?: DeviceRow | null, placed = false): BotNames {
  const { t } = useInterfaceTranslation();
  const bots = useTalkBots(row);
  return useMemo(() => {
    const fallback = t("desk.name");
    return (id: string) => {
      const bot = bots.find((one) => one.id === id);
      return (bot && (placed ? placedName(bot, t) : bot.name)) || fallback;
    };
  }, [bots, placed, t]);
}

/** Bot `bot`'s face at `size`, as `useTalkBots` holds it; Hide's for one no longer held. */
export function TalkFace({ bot, row, size, agent }: { bot: string; row: DeviceRow | null | undefined; size: "line" | "message"; /** The agent it runs on, worn at the face's corner over a message. */ agent?: string | null }) {
  const bots = useTalkBots(row);
  const face = bots.find((one) => one.id === bot) ?? HIDE_FACE;
  return <span className="flex shrink-0" data-desk-talk-face={bot}><BotFace bot={face} size={size} agent={agent} /></span>;
}

/** The names of the bots a message's words may call with `@`, drawn as `BotMention` there; none outside a talk between bots. */
export const BotWordNames = createContext<readonly string[]>([]);

/**
 * What a thread's conversation reads of the bots taking part in it (PRD 3): each bot's face and name, each message's tag,
 * the guest's first answer, where the conclusion went, and, while a talk used its count up, who asks and `3번 더`.
 */
export type ChatTalk = {
  names: BotNames;
  /** Where a bot of another device lives, said beside its name (PRD bot-other-device frame 2); none for this machine's. */
  deviceOf: (bot: string) => string | undefined;
  faceOf: (bot: string) => DeskBotFaceOf;
  /** The bot the thread's messages with no `@` go to, whose replies the conversation's writer already wears. */
  seat: string;
  tags: ReadonlyMap<number, MessageTag>;
  /** The reply that concluded the talk, and the conversation its conclusion went back to (`↩ 결론을 … 가져갔어요`). */
  back: { item: number; to: string; used: number; total: number } | null;
  /** The talk used its count up: the bot whose question heads the card, and `3번 더` while the core says it stands. */
  out: { starter: string; used: number; more: (() => Promise<TalkMoreAnswer>) | null } | null;
};

const NO_TAGS: ReadonlyMap<number, MessageTag> = new Map();

/**
 * Thread `row`'s talk as its conversation reads it; none for a thread its room's bot alone answers. A room's conversation
 * that holds answers of bots called there (`calledThread`) reads their faces and names alone, `gone` naming a deleted one,
 * so its words never read as the room's bot's.
 */
export function chatTalkOf(row: DeskThreadRow | null, items: readonly DeskItem[], bots: readonly TalkBotFace[], fallback: string, more: ((thread: number) => Promise<TalkMoreAnswer>) | null, gone = fallback): ChatTalk | null {
  const room = row?.source === "conversation" && items.some((item) => calledThread(item) !== null);
  const names = (id: string) => bots.find((bot) => bot.id === id)?.name || (room ? gone : fallback);
  const deviceOf = (bot: string) => bots.find((one) => one.id === bot)?.device;
  const faceOf = (bot: string) => bots.find((one) => one.id === bot) ?? HIDE_FACE;
  if (row && room) return { names, deviceOf, faceOf, seat: rowBot(row), tags: NO_TAGS, back: null, out: null };
  if (!row?.participants?.length) return null;
  const talk = row.talk;
  const lead = row.participants.find((one) => one.role === "lead")?.bot ?? row.lead ?? row.bot ?? "";
  return {
    names,
    deviceOf,
    faceOf,
    seat: lead,
    tags: messageTags(items, row),
    back: talk?.ended !== undefined && otherBots(row).length > 0 ? { item: talk.ended, to: backTo(row), used: talk.used, total: talk.total } : null,
    out: talk?.out ? { starter: talkStarter(row), used: talk.used, more: talk.more && more ? () => more(row.number) : null } : null,
  };
}

/** What a press of `3번 더` came to: taken, or the core's refusal code. */
export type TalkMoreAnswer = { ok: true } | { ok: false; code: string };

/** `3번 더` (PRD 4): three more calls for the thread's talk, the call the count stopped goes; taken, or why not. */
export async function talkMore(thread: number): Promise<TalkMoreAnswer> {
  const answer = await callDeskThreads({ talk_more: { thread } });
  return answer.ok ? { ok: true } : { ok: false, code: answer.code };
}

/** The window's thread talk, from the desk's bots. */
export function useChatTalk(row: DeskThreadRow | null, items: readonly DeskItem[], thread: number | null, more: ((thread: number) => Promise<TalkMoreAnswer>) | null = talkMore): ChatTalk | null {
  const { t } = useInterfaceTranslation();
  const bots = useTalkBots(row);
  return useMemo(() => (thread === null ? null : chatTalkOf(row, items, bots, t("desk.name"), more, t("automationScreen.botGone"))), [row, items, bots, thread, t, more]);
}

/** The bar over a talk's messages (frames 3, 5): what ends it at the left, `주고받기 n / N` at the right, in the warning colour once used up. */
export function TalkBar({ talk, size = "desktop" }: { talk: DeskThreadTalk; size?: "desktop" | "phone" }) {
  const { t } = useInterfaceTranslation();
  return (
    <div className={cn("mx-lg mt-sm flex min-w-0 items-center gap-sm rounded-md bg-secondary px-md py-xs", size === "phone" ? "text-body" : "text-caption")} data-desk-talk-bar={talk.out ? "out" : "on"}>
      {talk.expect ? (
        <span className="flex min-w-0 items-baseline gap-sm">
          <span className="shrink-0 text-muted-foreground">{t("botTalk.until")}</span>
          <span className="min-w-0 truncate font-semibold text-foreground" data-desk-talk-expect="true">{talk.expect}</span>
        </span>
      ) : null}
      <span className={cn("ml-auto shrink-0 tabular-nums", talk.out ? "font-semibold text-warning" : "text-muted-foreground")} data-desk-talk-count={`${talk.used}/${talk.total}`}>{t("botTalk.count", { used: talk.used, total: talk.total })}</span>
    </div>
  );
}

/**
 * Where a guest bot came into the thread, `<bot>이 이 스레드에 들어왔어요 · 위 대화를 읽고 답해요` (frame 7), or left it,
 * `<bot>이 나갔어요` (PRD 5): its small face and the line, where the core placed it.
 */
export function GuestLine({ bot, row, joined, size = "desktop" }: { bot: string; row: DeviceRow | null; joined: boolean; size?: "desktop" | "phone" }) {
  const { t, i18n } = useInterfaceTranslation();
  const subject = withParticle(useTalkNames(row, true)(bot), "subject", i18n.language);
  return (
    <RuleLine align="start" className={cn("px-lg py-xs", size === "phone" && "text-caption")} data-desk-talk-guest={joined ? "joined" : "left"}>
      <TalkFace bot={bot} row={row} size="line" />
      <span className="truncate">{t(joined ? "botTalk.joined" : "botTalk.left", { subject })}</span>
    </RuleLine>
  );
}

/** `↩ 결론을 <bot> 대화로 가져갔어요 · N번 중 n번 썼어요` under the conclusion (frame 3). */
export function TalkBackLine({ to, used, total }: { to: string; used: number; total: number }) {
  const { t } = useInterfaceTranslation();
  return (
    <RuleLine align="start" className="pt-sm" data-desk-talk-back={to}>
      <CornerDownLeftIcon aria-hidden="true" className="size-(--size-icon-sm) shrink-0" />
      <span className="truncate">{t("botTalk.back", { name: to, used, total })}</span>
    </RuleLine>
  );
}

/**
 * `맥미니와 연결이 끊겼어요. 다시 이어지면 그동안의 답을 가져올게요.` at a thread's foot while it waits for a device
 * (PRD bot-other-device frame 4): one grey line with nothing to press, since it goes on by itself.
 */
export function DropLine({ device, size = "desktop" }: { device: string; size?: "desktop" | "phone" }) {
  const { t, i18n } = useInterfaceTranslation();
  return (
    <p role="status" className={cn("flex min-w-0 items-start gap-sm px-lg py-sm text-muted-foreground", size === "phone" ? "text-body" : "text-caption")} data-desk-drop={device}>
      <span className="flex h-lh shrink-0 items-center"><StatusMark mark="quiet" /></span>
      <span className="min-w-0 break-keep">{deviceLine("drop", device, t, i18n.language)}</span>
    </p>
  );
}

/** The third line of an ask from a bot of another device, which its face alone does not say: its name and its device (PRD bot-other-device frame 3). */
export function AskPlace({ bot }: { bot: DeskDeviceBot }) {
  return <span aria-hidden="true" className="pointer-events-none min-w-0 truncate" data-desk-ask-place={bot.device_id}>{bot.name} · {bot.device}</span>;
}
