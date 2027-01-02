// A bot's lasting conversation and the threads started from its messages (contract B1, B5): which conversation a bot
// has, which message each thread's line stands under, which lines fold, and what a line says. The core decides a
// thread's state and its mark; this only says where its line stands and how it reads, once, for every screen.

import type { TFunction } from "i18next";
import { threadTurnLine, type DeskJob, type LiveTurnFacts, type ThreadTurnLine } from "./desk";
import { botThreads } from "./deskBots";
import { askBot, otherBots, seatBot, talkLineWords, type BotNames } from "./botTalk";
import { deviceLine, workUnheard } from "./deviceBots";
import { limitStands } from "./deskLimit";
import { previewText } from "./deskThreads";
import { missionCounts } from "./missions";
import { deskAskLine, type AskOf } from "./ownAsks";
import type { DeskItem, DeskThreadAsk, DeskThreadBlocked, DeskThreadRow, DeskThreadsSection, Mission } from "./snapshot";
import { childHold, childMissionLine, childSessionsLine } from "./threadChildWork";

/** Bot `bot`'s lasting conversation; null before its first message. */
export function conversationRow(section: Pick<DeskThreadsSection, "bots"> | null | undefined, bot: string): DeskThreadRow | null {
  return botThreads(section, bot)?.conversation ?? null;
}

/** The threads a window knows were started from messages, by the message's item, each message's in the order they were opened. */
export type StartedThreads = ReadonlyMap<number, readonly DeskThreadRow[]>;

/** The row of two with the greater `rev`: a page's copy never takes the place of a newer one the section sent. */
const newer = (a: DeskThreadRow | undefined, b: DeskThreadRow): DeskThreadRow => (a && a.rev >= b.rev ? a : b);

/**
 * Whether `item` of a bot's main conversation is the letter that brought a thread's result. The bot's message about it is
 * headed by that thread (`ResultHead`), so the letter has no line of its own; a bot's call from a thread, a request, has one.
 */
export function bringsResult(item: { kind: string; thread?: number; letter_kind?: string }): boolean {
  return item.kind === "letter" && item.thread !== undefined && item.letter_kind === "report";
}

/** The threads whose results the main bot's replies among `items` tell, whose names head those replies (`ResultHead`). */
export type ToldThreads = ReadonlySet<number>;

export const NO_TOLD: ToldThreads = new Set();

export function toldThreads(items: readonly DeskItem[]): ToldThreads {
  const told = items.flatMap((item) => (item.kind === "reply" ? (item.automation_threads ?? []) : []));
  return told.length === 0 ? NO_TOLD : new Set(told);
}

/** `held` with every row of `rows` started from conversation `conversation`, or told by one of its replies (`told`), the newer copy of each. */
export function withStarted(held: ReadonlyMap<number, DeskThreadRow>, rows: readonly DeskThreadRow[], conversation: number, told: ToldThreads = NO_TOLD): ReadonlyMap<number, DeskThreadRow> {
  let next: Map<number, DeskThreadRow> | null = null;
  for (const row of rows) {
    if (row.origin?.conversation !== conversation && !told.has(row.number)) continue;
    const kept = newer(held.get(row.number), row);
    if (kept === held.get(row.number)) continue;
    next ??= new Map(held);
    next.set(row.number, kept);
  }
  return next ?? held;
}

/** The threads of `rows` started from conversation `conversation`'s messages, by message; every row's own start where none is named. */
export function startedByItem(rows: Iterable<DeskThreadRow>, conversation: number | null = null): StartedThreads {
  const byItem = new Map<number, DeskThreadRow[]>();
  for (const row of rows) {
    // A thread whose result is told here may have started in another conversation, or in none: it has no line here.
    if (!row.origin || (conversation !== null && row.origin.conversation !== conversation)) continue;
    const list = byItem.get(row.origin.item);
    if (list) list.push(row);
    else byItem.set(row.origin.item, [row]);
  }
  for (const list of byItem.values()) list.sort((a, b) => a.at_unix_ms - b.at_unix_ms || a.number - b.number);
  return byItem;
}

/** The titles of `rows`, by thread, as a result's head names them. */
export const threadTitles = (rows: Iterable<Pick<DeskThreadRow, "number" | "title">>): ReadonlyMap<number, string> => new Map([...rows].map((row) => [row.number, row.title]));

/** From this many lines under one message on, the finished ones fold into one (contract, drawing 00). */
export const LINES_FOLD = 4;

/**
 * What its agent being signed out, off or not installed holds up: a turn that stopped or a message that waits. A thread
 * at rest, or one that asks, holds nothing up, so its line reads as ever, and its box says why it cannot send once open.
 */
export function heldUp(row: Pick<DeskThreadRow, "state" | "blocked">): DeskThreadBlocked | null {
  return row.state === "stopped" || row.state === "waiting" ? row.blocked : null;
}

/** Whether nothing of the thread runs, waits or is left to read: what `지난 스레드 n개 더 보기` folds. */
export function pastThread(row: Pick<DeskThreadRow, "state" | "unread" | "mark" | "child_work">): boolean {
  return row.state === "done" && !row.unread && !row.child_work && (row.mark === "quiet" || row.mark === "unknown");
}

/** The lines drawn under one message and how many past ones fold: all of them under four, and the one open at the right always. */
export function shownLines(rows: readonly DeskThreadRow[], open: number | null, unfolded: boolean): { shown: readonly DeskThreadRow[]; folded: number } {
  if (unfolded || rows.length < LINES_FOLD) return { shown: rows, folded: 0 };
  const shown = rows.filter((row) => row.number === open || !pastThread(row));
  return { shown, folded: rows.length - shown.length };
}

/** What a line reads of its thread's 내 차례 line: the words, who asks, and since when. */
export type LineAsk = AskOf & Pick<DeskThreadAsk, "bot" | "asker"> & { since_unix_ms: number };

/** How a line reads: the colour its second line takes, and whether its title stands back. */
export type LineTone = "ask" | "read" | "stop" | "quiet";

/**
 * What a thread's line says under its title: `text` in its tone, else the turn its agent runs now (`WorkingLine`), whose
 * time the line counts either way. `yields` names what these words give way to, absent on what the operator acts on
 * (operator 2026-12-22: the bot's step over its session's name read as two owners in one grey): `work`, what its bot does
 * or its last reply, to whatever its missions and sessions do; `ask`, a question of one of them once read, only to a line
 * of theirs that says that question.
 */
export type LineWords = { tone: LineTone; text: string | null; turn: ThreadTurnLine | null; yields?: "work" | "ask" };

/** What a line says while its work says `work` in the one line it has: that, where its own words yield, over the turn that keeps its time. */
export const overWork = (words: LineWords, work: string | null): LineWords => (words.yields === "work" && work !== null ? { ...words, text: work } : words);

const BLOCKED = {
  agent_off: "desk.line.blocked.agent_off",
  not_installed: "desk.line.blocked.not_installed",
  signed_out: "desk.line.blocked.signed_out",
  node_missing: "desk.line.blocked.node_missing",
  install_failed: "desk.line.blocked.install_failed",
} as const satisfies Record<DeskThreadBlocked, string>;

/**
 * A line's second line, the first that holds (drawing 00): what only the operator can undo (its agent signed out, off or
 * not installed), what it asks, read or not, its agent's turn or its wait for a seat, that its answer did not finish,
 * else Hide AI's line about its last reply. `ask` is its 내 차례 line, `resting` the same one once read.
 */
export function lineWords(row: DeskThreadRow, at: { ask: LineAsk | null; resting: LineAsk | null; live: LiveTurnFacts | null; agent: string; /** The usage limit it stopped at, in words (`useLimitWords`). */ limit?: string; jobs: Readonly<Record<string, DeskJob>>; /** Its last reply stands right over the line, as a called bot's answer in its room, so the line says nothing of it again. */ said?: boolean; /** The words stand in the message of the bot that leads the thread, which names it already. */ inMessage?: boolean; /** The bots' names and the language, for a thread more than its room's bot takes part in (PRD bot-to-bot-talk 3). */ talk?: { names: BotNames; language: string } }, t: TFunction<"translation">): LineWords {
  const own = ownLineWords(row, at, t);
  if (!at.talk) return own;
  if (heldUp(row) === null) {
    if (waitsForDevice(row, at.ask, own)) return { tone: "quiet", text: deviceLine("short", row.reconnecting!.device, t, at.talk.language), turn: null };
    // Its card on another device, and work that went with one, say whole what they ask (PRD bot-other-device, frames 3 and 5).
    if (own.tone === "ask" && (at.ask?.lost || (at.ask?.device_bot && at.ask.ask.kind === "approval"))) return own;
  }
  if (at.inMessage && otherBots(row).length === 0) return own;
  // The ask the words are (`ownLineWords`): one waiting, else one read and left; what holds the thread up is no bot's.
  const asked = heldUp(row) === null ? (at.ask ?? at.resting) : null;
  return talkLineWords(row, own, at.talk.names, t, at.talk.language, asked ? (askBot(asked) ?? null) : null, at.inMessage);
}

/**
 * Whether the line says that the thread waits for a device to connect again (PRD bot-other-device, frame 4): the bot that
 * takes its messages or the one that asks is on it, or nothing else of the thread runs or asks meanwhile.
 */
function waitsForDevice(row: DeskThreadRow, ask: LineAsk | null, own: LineWords): boolean {
  const away = row.reconnecting?.device_id;
  if (away === undefined) return false;
  if (row.device_bots?.some((bot) => bot.id === seatBot(row) && bot.device_id === away) || ask?.device_bot?.device_id === away) return true;
  return own.tone !== "ask" && (own.turn === null || workUnheard(row));
}

const YIELDS = { yields: "work" } as const;

function ownLineWords(row: DeskThreadRow, at: Parameters<typeof lineWords>[1], t: TFunction<"translation">): LineWords {
  const held = heldUp(row);
  if (held !== null) return { tone: "ask", text: t(BLOCKED[held], { agent: at.agent }), turn: null };
  if (at.ask) return { tone: "ask", text: deskAskLine(at.ask, t), turn: null };
  const turn = threadTurnLine(at.live, row, row.state === "asking", row.waiting_since_unix_ms ?? null);
  // A wait for a seat is the operator's to take back (`취소`), so it stays.
  if (turn) return { tone: "quiet", text: null, turn, ...(row.state === "waiting" ? {} : YIELDS) };
  if (at.resting) return { tone: "quiet", text: deskAskLine(at.resting, t), turn: null, ...(at.resting.ask.kind === "mission" || at.resting.ask.kind === "session" ? { yields: "ask" as const } : {}) };
  if (row.state === "stopped" && !row.stop_settled) return { tone: "stop", text: at.limit ?? t("desk.notice.turn_failed"), turn: null };
  if (at.said) return { tone: "quiet", text: null, turn: null, ...YIELDS };
  const text = previewText(row, at.jobs, t)?.text ?? null;
  return row.mark === "done" ? { tone: "read", text, turn: null } : { tone: "quiet", text, turn: null, ...YIELDS };
}

/**
 * What a thread says where it has one line for it (개요, `모든 스레드`, `외부 대화`): as its line in the conversation
 * (`lineWords`), and while its missions or sessions work, what they do in place of words that yield, the mission's
 * first (`ThreadChildWork` draws the same two under the conversation's line).
 */
export function rowWords(row: DeskThreadRow, at: Parameters<typeof lineWords>[1] & { mission: Mission | null }, t: TFunction<"translation">): LineWords {
  const words = lineWords(row, at, t);
  const work = words.yields === "work" ? (row.child_work ?? null) : null;
  if (!work) return words;
  const more = (name: string, count: number) => (count > 0 ? `${name} ${t("desk.running.more", { count })}` : name);
  if (at.mission) {
    const { done, total } = missionCounts(at.mission);
    const now = childMissionLine(at.mission, row.asking_missions?.includes(at.mission.id) ?? false, t);
    return overWork(words, [t("desk.row.mission", { done, total }), now.words && more(now.words, now.more)].filter(Boolean).join(" · "));
  }
  const line = childSessionsLine(work.sessions ?? []);
  if (!line) return words;
  const hold = childHold(line.named);
  return overWork(words, more([line.named.title, hold && t(hold)].filter(Boolean).join(" · "), line.rest.length));
}

/** One reference for a thread everywhere, including a turn whose live start is not known: a computer before `bot_turns` sends a phone none. */
export function lineAt(row: DeskThreadRow, words: Pick<LineWords, "turn"> | null, ask: LineAsk | null): number {
  return words?.turn?.since ?? ask?.since_unix_ms ?? row.moved_at_unix_ms ?? row.last_reply_at_unix_ms ?? row.last_at_unix_ms;
}

/** Whether the line's answer can be asked for again in place: it stopped with one unfinished, nothing only the operator can undo holds it, and its agent's limit does not stand. */
export function lineRetries(row: Pick<DeskThreadRow, "state" | "stop_settled" | "blocked" | "limit">, now: number): boolean {
  return row.state === "stopped" && !row.stop_settled && row.blocked === null && !limitStands(row.limit, now);
}
