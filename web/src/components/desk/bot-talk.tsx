// What a thread shows of bots talking to bots (PRD bot-to-bot-talk 3, 4; Doop frames 3, 5, 7): the bar over its messages
// (`받으면 끝` and `주고받기 n / N`), the line over a guest's first answer, the line under the conclusion that went back,
// and what its conversation reads of every bot taking part. The words are `botTalk.ts`'s; the desktop and the phone draw
// these same parts.

import { CornerDownLeftIcon } from "lucide-react";
import { createContext, useContext, useMemo } from "react";
import { backTo, messageTags, secondBot, talkStarter, type BotNames, type MessageTag } from "../../botTalk";
import { callDeskThreads } from "../../deskThreadCall";
import { deskAskItem } from "../../ownAsks";
import { useInterfaceTranslation } from "../../i18n/client";
import { withParticle } from "../../i18n/particle";
import { cn } from "../../lib/utils";
import type { DeskBot, DeskItem, DeskThreadRow, DeskThreadTalk } from "../../snapshot";
import { useShellStore } from "../../store";
import { BotFace, type DeskBotFaceOf } from "../bot-mark";
import { RuleLine } from "../conversation/rule-line";
import { HIDE_FACE } from "../../deskBots";

/** A bot as these parts draw it: its id with its face. */
export type TalkBotFace = DeskBotFaceOf & { id: string };

/**
 * Where a thread's lines, rows and head read this machine's bots, a hook over one store: the window's, or the phone's,
 * which its screens provide.
 */
export const TalkBots = createContext<{ useBots: () => readonly TalkBotFace[] }>({ useBots: () => useShellStore((s) => s.desk?.bots ?? NO_BOTS) });

const NO_WORDS: readonly string[] = [];

/** The bots' names whose `@` a conversation's words draw in the accent, while the core lets a person call a bot (`on`); none otherwise. */
export function useBotWords(on: boolean): readonly string[] {
  const bots = useContext(TalkBots).useBots();
  return useMemo(() => (on ? bots.map((bot) => bot.name) : NO_WORDS), [on, bots]);
}

/** The bots' names, Hide's own for one no longer held. */
export function useTalkNames(): BotNames {
  const { t } = useInterfaceTranslation();
  const bots = useContext(TalkBots).useBots();
  return useMemo(() => {
    const fallback = t("desk.name");
    return (id: string) => bots.find((bot) => bot.id === id)?.name || fallback;
  }, [bots, t]);
}

/** Bot `bot`'s face at `size`, as `TalkBots` holds it; Hide's for one no longer held. */
export function TalkFace({ bot, size }: { bot: string; size: "line" | "message" }) {
  const bots = useContext(TalkBots).useBots();
  const face = bots.find((one) => one.id === bot) ?? HIDE_FACE;
  return <span className="flex shrink-0" data-desk-talk-face={bot}><BotFace bot={face} size={size} /></span>;
}

/** The names of the bots a message's words may call with `@`, drawn as `BotMention` there; none outside a talk between bots. */
export const BotWordNames = createContext<readonly string[]>([]);

/**
 * What a thread's conversation reads of the bots taking part in it (PRD 3): each bot's face and name, each message's tag,
 * the guest's first answer, where the conclusion went, and, while a talk used its count up, who asks and `3번 더`.
 */
export type ChatTalk = {
  names: BotNames;
  faceOf: (bot: string) => DeskBotFaceOf;
  /** The bot the thread's messages with no `@` go to, whose replies the conversation's writer already wears. */
  seat: string;
  tags: ReadonlyMap<number, MessageTag>;
  /** The reply that concluded the talk, and the conversation its conclusion went back to (`↩ 결론을 … 가져갔어요`). */
  back: { item: number; to: string; used: number; total: number } | null;
  /** The question that waits in it from a bot not the one taking its messages (its guest): its card's item and that bot (`asks[].asker`). */
  asker: { item: number; bot: string } | null;
  /** The talk used its count up: the bot whose question heads the card, and `3번 더` while the core says it stands. */
  out: { starter: string; used: number; more: (() => Promise<TalkMoreAnswer>) | null } | null;
};

const NO_BOTS: readonly DeskBot[] = [];

/** Thread `row`'s talk as its conversation reads it; none for a thread its room's bot alone answers. */
export function chatTalkOf(row: DeskThreadRow | null, items: readonly DeskItem[], bots: readonly TalkBotFace[], fallback: string, more: ((thread: number) => Promise<TalkMoreAnswer>) | null, asker: ChatTalk["asker"] = null): ChatTalk | null {
  if (!row?.participants?.length) return null;
  const names = (id: string) => bots.find((bot) => bot.id === id)?.name || fallback;
  const talk = row.talk;
  const lead = row.participants.find((one) => one.role === "lead")?.bot ?? row.lead ?? row.bot ?? "";
  return {
    names,
    faceOf: (bot) => bots.find((one) => one.id === bot) ?? HIDE_FACE,
    seat: lead,
    tags: messageTags(items, row),
    back: talk?.ended !== undefined && secondBot(row) ? { item: talk.ended, to: backTo(row), used: talk.used, total: talk.total } : null,
    asker,
    out: talk?.out ? { starter: talkStarter(row), used: talk.used, more: talk.more && more ? () => more(row.number) : null } : null,
  };
}

/** A question of 내 차례 another bot asks in a thread, as its card there reads it: the card's item and the bot (`asker`). */
export function askerOf(ask: { id: string; asker?: string } | null): ChatTalk["asker"] {
  const item = ask?.asker ? deskAskItem(ask.id) : null;
  return item !== null && ask?.asker ? { item, bot: ask.asker } : null;
}

/** What a press of `3번 더` came to: taken, or the core's refusal code. */
export type TalkMoreAnswer = { ok: true } | { ok: false; code: string };

/** `3번 더` (PRD 4): three more calls for the thread's talk, the call the count stopped goes; taken, or why not. */
export async function talkMore(thread: number): Promise<TalkMoreAnswer> {
  const answer = await callDeskThreads({ talk_more: { thread } });
  return answer.ok ? { ok: true } : { ok: false, code: answer.code };
}

/** The window's thread talk, from the desk's bots. */
export function useChatTalk(row: DeskThreadRow | null, items: readonly DeskItem[], thread: number | null, more: ((thread: number) => Promise<TalkMoreAnswer>) | null = talkMore, asker: ChatTalk["asker"] = null): ChatTalk | null {
  const { t } = useInterfaceTranslation();
  const bots = useContext(TalkBots).useBots();
  return useMemo(() => (thread === null ? null : chatTalkOf(row, items, bots, t("desk.name"), more, asker)), [row, items, bots, thread, t, more, asker]);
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
export function GuestLine({ bot, joined, size = "desktop" }: { bot: string; joined: boolean; size?: "desktop" | "phone" }) {
  const { t, i18n } = useInterfaceTranslation();
  const subject = withParticle(useTalkNames()(bot), "subject", i18n.language);
  return (
    <RuleLine align="start" className={cn("px-lg py-xs", size === "phone" && "text-caption")} data-desk-talk-guest={joined ? "joined" : "left"}>
      <TalkFace bot={bot} size="line" />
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
