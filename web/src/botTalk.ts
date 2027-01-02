// Bots talking to bots in a thread (PRD bot-to-bot-talk 3): which bots the box's `@` menu offers, who a message with no
// `@` goes to, which bot's face a thread and each of its messages wear, and what a talk between bots says on its lines.
// The core decides who takes part, how a talk counts and when it ends (`lead`, `participants`, `talk`, `call`,
// `reply.bot`); this words it once for the desktop and the phone. A message's `@name` is only drawn: the bots a person
// picks go to the core by id (`DeskThreadSend.to`).

import type { TFunction } from "i18next";
import { rowBot } from "./deskBots";
import { deviceLine, unreachableWords, withDeviceBots, type DeviceRow, type TalkBotFace } from "./deviceBots";
import { withParticle } from "./i18n/particle";
import type { LineWords } from "./talkLines";
import type { DeskBot, DeskBotUnreachable, DeskDeviceBot, DeskItem, DeskThreadRow } from "./snapshot";

/** What these rules read of a thread's row. */
export type TalkRow = Pick<DeskThreadRow, "bot" | "lead" | "participants" | "talk">;

/** The bots a thread takes, its lead among them, in a core that does not say (`desk.thread_bots`): one from before more than two. */
const OLDER_THREAD_BOTS = 2;

/** A bot's name by its id, as the screen draws it. */
export type BotNames = (bot: string) => string;

/** Whether this core lets a person call another bot with `@` (`desk.bot_talk`): an older core would refuse `send.to`. */
export function botTalkOn(desk: { bot_talk?: boolean } | null | undefined): boolean {
  return desk?.bot_talk === true;
}

/**
 * Where a question of 내 차례 stands and who asks it (PRD bot-to-bot-talk 5): a guest's card stands in the thread it takes
 * part in (`in_thread`), its own seat's number being `thread`; the face is its asker's, else its room bot's.
 */
export const askThread = (ask: { thread: number; in_thread?: number }): number => ask.in_thread ?? ask.thread;
export const askBot = <A extends { bot?: string | null; asker?: string }>(ask: A): A["bot"] | string => ask.asker ?? ask.bot;
/** Whether question `ask` stands in thread `thread`. */
export const asksIn = (ask: { thread: number; in_thread?: number }, thread: number): boolean => askThread(ask) === thread;

/**
 * Who asks question card `item`: the bot it names, else the bot that started a talk that used its count up (`starter`); none
 * for the bot that takes the thread's messages, as a card kept from before a guest of this machine was named reads.
 */
export const cardBot = (item: { bot?: string }, starter: string | undefined): string | undefined => item.bot ?? starter;

/** The bot that takes a thread's messages with no `@`: its lead, else its room's bot. */
export function seatBot(row: Pick<TalkRow, "bot" | "lead">): string {
  return row.lead ?? rowBot(row);
}

/** The bots taking part beside the one that leads: the room's bot that called it first, then its guests; none while one bot alone does. */
export function otherBots(row: Pick<TalkRow, "participants">): NonNullable<TalkRow["participants"]> {
  return row.participants?.filter((one) => one.role !== "lead") ?? [];
}

/** The room's bot that called the thread's lead from its conversation; none for any other thread. */
function callerBot(row: Pick<TalkRow, "participants">): string | null {
  return row.participants?.find((one) => one.role === "caller")?.bot ?? null;
}

/** Bots `bots` in one breath, as a sentence names several (`마케팅, 개발`). */
const listed = (bots: readonly { bot: string }[], names: BotNames): string => bots.map((one) => names(one.bot)).join(", ");

/** The face a thread wears where it is listed (its line under a message, its row in a list): its lead's when another bot leads, or when it answers for bots called in its room; none keeps its agent's logo. */
export function lineFaceBot(row: Pick<TalkRow, "bot" | "lead"> & Pick<DeskThreadRow, "in_room">): string | null {
  return row.lead ?? (row.in_room ? rowBot(row) : null);
}

/** The face a thread's head wears: the bot that takes its messages, while more than its room's bot alone takes part; none keeps its agent's logo. */
export function headFaceBot(row: TalkRow): string | null {
  return row.participants?.length ? seatBot(row) : null;
}

/** A bot as the `@` list reads it: its id, its face and name, and its role's first sentence. */
export type ListedBot = Pick<DeskBot, "id" | "name" | "default" | "look"> & { photo?: DeskBot["photo"]; role?: string | null };

/**
 * One bot of the `@` menu's 봇 group. `dimmed` says why it cannot be picked: the thread already holds as many bots as it
 * takes, with those the message names, and this one is not among them (`full`, or `most` in a room, where the message
 * opens the thread), or it lives on a device no message reaches now; one that takes part already is picked while its
 * device is away, since the core keeps what it is told until the two are connected again.
 */
export type MentionBot = { bot: TalkBotFace; dimmed: "full" | "most" | DeskBotUnreachable | null };

/** What the menu says at the end of a bot's line: why it is dimmed, that a message waits for its device, else its role, led by its device's name when it lives on another. */
export function mentionBotWords({ bot, dimmed }: MentionBot, t: TFunction<"translation">, language: string): string {
  if (dimmed === "full" || dimmed === "most") return t(`botTalk.menu.${dimmed}`);
  if (dimmed) return unreachableWords({ ...bot, unreachable: dimmed }, t, language);
  if (bot.unreachable && bot.device) return deviceLine("box", bot.device, t, language);
  return [bot.device, bot.role].filter(Boolean).join(" · ");
}

/** What the `@` menu reads of the threads this window holds to know which bots were called, and when. */
export type CalledRow = Pick<DeskThreadRow, "bot" | "lead" | "participants" | "last_at_unix_ms">;

/** When each bot last took part in a thread of another bot's room, which is where a call takes it. */
function lastCalls(rows: readonly CalledRow[]): ReadonlyMap<string, number> {
  const calls = new Map<string, number>();
  for (const row of rows) {
    const called = [row.lead, ...(row.participants ?? []).map((one) => one.bot)];
    for (const bot of called) if (bot && bot !== rowBot(row)) calls.set(bot, Math.max(calls.get(bot) ?? 0, row.last_at_unix_ms));
  }
  return calls;
}

/** What the `@` menu and the box's line under it read of the desk: its bots, and how many a thread takes. */
export type MentionDesk = { bots?: readonly ListedBot[]; device_bots?: readonly DeskDeviceBot[]; bot_talk?: boolean; thread_bots?: number } | null | undefined;

/** Where the box with the `@` menu writes: a bot's room conversation, or a thread. */
export type MentionPlace = { room: string } | { row: TalkRow & Pick<DeviceRow, "device_bots"> };

/**
 * The `@` menu's 봇 group (PRD 3, `@` 메뉴), this machine's bots and the ones of the devices it opens in one list: in a room
 * every other bot, which a pick opens a new thread with; in a thread
 * every bot, the one taking its messages first (`@lead` alone goes as a message with no `@` does), then the others taking
 * part, and one more dimmed once the thread, with the bots the message names already (`named`), holds all it takes.
 * The rest stand by when each was last called in `rows`, the threads this window holds, newest first, and one never
 * called there after them in Hide's own order (operator 2026-12-21); one no message reaches now stands dimmed after every
 * other, but one taking part whose device is away, which keeps its place, and one its device keeps no more is not listed (PRD bot-other-device 3).
 * What follows `@` finds a bot by its name, its role or its device's name. None while there is one bot alone, which no `@`
 * of a bot would change, nor from a core that cannot take a bot's `@`.
 */
export function mentionBots(desk: MentionDesk, place: MentionPlace, query: string, rows: readonly CalledRow[] = [], named: readonly string[] = []): MentionBot[] {
  if (!desk || !botTalkOn(desk)) return [];
  const lead = "row" in place ? seatBot(place.row) : null;
  const taking = "row" in place ? (place.row.participants ?? []).map((one) => one.bot) : [];
  const takes = (bot: { id: string }) => bot.id === lead || taking.includes(bot.id);
  // The devices' list leaves out one that may not be opened or is too old, so a bot taking part is read from its thread, which says why and carries no role.
  const here = "row" in place ? place.row.device_bots?.filter(takes).map((bot) => ({ ...bot, role: bot.role ?? desk.device_bots?.find((one) => one.id === bot.id)?.role })) : undefined;
  const listed = withDeviceBots((desk.bots ?? []).map((bot) => ({ ...bot, photo: bot.photo ?? null })), here, desk.device_bots).filter((bot) => bot.unreachable !== "gone");
  if (listed.length < 2) return [];
  const needle = query.toLocaleLowerCase();
  const hit = (bot: TalkBotFace) => [bot.name, bot.role, bot.device].some((words) => words?.toLocaleLowerCase().includes(needle));
  const calls = lastCalls(rows);
  const barred = (bot: TalkBotFace) => (bot.unreachable === "not_connected" && takes(bot) ? null : (bot.unreachable ?? null));
  const full = (bot: TalkBotFace) => { const held = botsWith(place, named); return held.size >= threadBots(desk) && !held.has(bot.id); };
  const standing = (bot: TalkBotFace) => (barred(bot) ? 3 : bot.id === lead ? 0 : takes(bot) ? 1 : 2);
  return listed.filter((bot) => hit(bot) && !("room" in place && bot.id === place.room))
    .sort((a, b) => standing(a) - standing(b) || (calls.get(b.id) ?? 0) - (calls.get(a.id) ?? 0))
    .map((bot) => ({ bot, dimmed: barred(bot) ?? (full(bot) ? ("room" in place ? "most" : "full") : null) }));
}

const threadBots = (desk: MentionDesk): number => desk?.thread_bots ?? OLDER_THREAD_BOTS;

/** The bots a thread holds once a message in `place` that names `named` goes: the one leading it, the others taking part and those it names. */
function botsWith(place: MentionPlace, named: readonly string[]): ReadonlySet<string> {
  const held = "row" in place ? [seatBot(place.row), ...(place.row.participants ?? []).map((one) => one.bot)] : [place.room];
  return new Set([...held, ...named]);
}

/** How many bots a lead hands work to, in words: one is named by its name. */
const COUNTS = ["botTalk.takes.two", "botTalk.takes.three", "botTalk.takes.four"] as const;

/**
 * Who takes the message the box holds (mission-194, M7), said under it once its words name a bot with `@`: that one bot
 * (`제작이 받아요`), or, when they name several, the bot that leads, which hands the work out and answers once (`Hide가
 * 받아서 둘에게 나눠 줘요`); that they are more than a thread takes, as the core would refuse it. Null while they name none.
 */
export function takesWords(desk: MentionDesk, place: MentionPlace, named: readonly string[], names: BotNames, t: TFunction<"translation">, language: string): string | null {
  if (named.length === 0) return null;
  const subject = (bot: string) => withParticle(names(bot), "subject", language);
  if (botsWith(place, named).size > threadBots(desk)) return t(threadBots(desk) > OLDER_THREAD_BOTS ? "botTalk.refused.desk_thread_bots_full" : "botTalk.refused.desk_thread_two_bots");
  if (named.length === 1) return t("botTalk.takes.one", { subject: subject(named[0]!) });
  const lead = "row" in place ? seatBot(place.row) : place.room;
  const others = named.filter((bot) => bot !== lead);
  const count = COUNTS[others.length - 2];
  return t("botTalk.takes.lead", { subject: subject(lead), others: count ? t(count) : listed(others.map((bot) => ({ bot })), names) });
}

/** Whether a person can call another bot from bot `room`'s conversation, which its box then says. */
export function canCallBots(desk: Parameters<typeof mentionBots>[0], room: string): boolean {
  return mentionBots(desk, { room }, "").length > 0;
}

/**
 * What a thread's box says before its words (PRD 3; frames 2, 3, 5, 7): who an `@`-less message goes to. Its question
 * once a talk used its count up, `끼어들기` while bots talk, the lead with its guests' `@`, the lead that is not its room's
 * bot; none for a thread its room's bot alone answers, whose box keeps its own words.
 */
export function boxWords(row: TalkRow, names: BotNames, t: TFunction<"translation">): string | null {
  if (!row.participants?.length) return null;
  const lead = names(seatBot(row));
  const others = otherBots(row);
  if (row.talk?.out) return t(others.length > 1 ? "botTalk.box.outAll" : "botTalk.box.out");
  if (row.talk && row.talk.ended === undefined) return t("botTalk.box.cutIn", { name: lead });
  if (callerBot(row) !== null) return t("botTalk.box.cutIn", { name: lead });
  if (others.length > 0) return t("botTalk.box.guest", { lead, guest: listed(others, names) });
  return t("botTalk.box.lead", { name: lead });
}

/**
 * What a thread's head says after its number (frames 2, 3, 7): who answers, who called it, who joined; none for its room's
 * bot alone. `names` says a bot of another device by its device too, and a thread one of them leads alone names it in place
 * of `… 답해요` (`맥미니의 빌드`, PRD bot-other-device frame 2).
 */
export function headWords(row: TalkRow & DeviceRow, names: BotNames, t: TFunction<"translation">, language: string): string | null {
  if (!row.participants?.length) return null;
  const caller = callerBot(row);
  if (caller !== null) return t("botTalk.head.called", { subject: withParticle(names(caller), "subject", language) });
  const others = otherBots(row);
  if (others.length > 0) return t("botTalk.head.joined", { name: listed(others, names) });
  if (row.device_bots?.some((bot) => bot.id === seatBot(row))) return names(seatBot(row));
  return t("botTalk.head.leads", { subject: withParticle(names(seatBot(row)), "subject", language) });
}

/** The words beside a bot's name over its message in a talk (frames 3, 5, 7). */
export type MessageTag = { kind: "woke"; n: number } | { kind: "called" } | { kind: "end" } | { kind: "out" };

/** A tag's words. */
export function tagWords(tag: MessageTag, t: TFunction<"translation">): string {
  return tag.kind === "woke" ? t("botTalk.tag.woke", { n: tag.n }) : t(`botTalk.tag.${tag.kind}`);
}

/**
 * Each message's tag in thread `row`, by item (frames 3, 5, 7): a bot's call `@로 깨움 · n`; the reply that concluded the
 * talk `결론 · 아무도 안 부름`; the bot's message whose call the count held `주고받기를 다 써서 멈춤`; a guest's reply
 * `@로 부름`. Empty for a thread its room's bot alone answers. Which bots a person's message named is not read from its
 * words, so the lead's reply carries no tag of its own.
 */
export function messageTags(items: readonly DeskItem[], row: TalkRow): ReadonlyMap<number, MessageTag> {
  const tags = new Map<number, MessageTag>();
  if (!row.participants?.length) return tags;
  const talk = row.talk;
  for (const item of items) {
    if (item.kind === "user") {
      if (talk?.held === item.id) tags.set(item.id, { kind: "out" });
      else if (item.call) tags.set(item.id, { kind: "woke", n: item.call.n });
    } else if (item.kind === "reply") {
      if (talk?.ended === item.id) tags.set(item.id, { kind: "end" });
      // A bot of another device names itself on every reply, the lead's own included.
      else if (item.bot && item.bot !== seatBot(row)) tags.set(item.id, { kind: "called" });
    }
  }
  return tags;
}

/** A guest coming into the thread or leaving it, where the core placed it: the bot, and which (frame 7; PRD 5, 손님 봇을 지우거나 끔). */
export function guestNotice(item: DeskItem): { bot: string; joined: boolean } | null {
  return item.kind === "notice" && (item.notice === "guest_joined" || item.notice === "guest_left") && item.detail ? { bot: item.detail, joined: item.notice === "guest_joined" } : null;
}

/** Whether `item` tells that a message or a call never got its bot to work, which is Hide's line and no bot's message. */
export function callNotice(item: DeskItem): boolean {
  return item.kind === "notice" && (item.notice === "bot_refused" || item.notice === "seats_full" || item.notice === "bot_held");
}

/** The bot that started the talk, whose question heads the card when the count runs out (PRD 7): the core's `starter`, else, from a core before it, the lead. */
export function talkStarter(row: TalkRow): string {
  return row.talk?.starter ?? seatBot(row);
}

/** Where the conclusion went (`↩ 결론을 <bot> 대화로 가져갔어요`, frame 3): the bot that called, else the room's bot. */
export function backTo(row: TalkRow): string {
  return callerBot(row) ?? rowBot(row);
}

/**
 * What a thread's line says while more than its room's bot takes part (frames 2, 3, 5, 7): a talk that used its count up
 * asks the person to decide, a concluded one says between whom and how many times, or, when its lead answered for
 * several, whom it was with (mission-194, picture 3), guests at work say they are in it, and any other words lead with
 * the bot whose they are, `<bot>이 @나: …` for its question: `asker` while they are what a bot asks, read or not, else the
 * bot that takes the thread's messages, which `headed` words, standing in that bot's own message, name no second time.
 */
export function talkLineWords(row: TalkRow & Pick<DeskThreadRow, "state">, words: LineWords, names: BotNames, t: TFunction<"translation">, language: string, asker: string | null = null, headed = false): LineWords {
  if (!row.participants?.length) return words;
  const talk = row.talk;
  const lead = names(seatBot(row));
  const by = asker === null ? lead : names(asker);
  const others = otherBots(row);
  const led = (text: string, bot: string) => (headed && bot === lead ? text : `${bot} · ${text}`);
  const working = others.filter((one) => one.role === "guest" && (one.state === "working" || one.state === "thinking"));
  const withThem = () => led(t("botTalk.line.with", { subject: withParticle(listed(working, names), "subject", language) }), lead);
  // The turn that runs is the lead's, or those of the bots it waits for, which it says by their names.
  if (words.turn) return working.length > 0 && row.participants.every((one) => one.role !== "lead" || one.state === "done") ? { ...words, text: withThem() } : words;
  if (talk?.out) return { tone: "ask", text: t("botTalk.line.out", { count: talk.used }), turn: null };
  if (words.tone === "ask") return words.text ? { ...words, text: t("botTalk.line.asks", { subject: withParticle(by, "subject", language), line: words.text }) } : words;
  const second = others[0];
  // A called bot's message says what its thread came to only by its answer there: a talk that ended without one left none (`ThreadSays`), unless its question waits.
  if (headed && talk?.ended !== undefined && row.state !== "asking") return { ...words, text: null };
  if (talk?.ended !== undefined && second) {
    return { ...words, text: others.length > 1 && callerBot(row) === null
      ? t("botTalk.line.together", { names: withParticle(listed(others, names), "with", language) })
      : t("botTalk.line.ended", { a: names(second.bot), b: lead, count: talk.used }) };
  }
  if (working.length > 0) return { tone: "quiet", text: withThem(), turn: null, yields: "work" };
  return words.text ? { ...words, text: led(words.text, by) } : words;
}
