// The bot thread chapter's world (ADR 0066, The room conversation; room.md,
// Opening a thread from a message): Hide Bot on with its default bot, Hide,
// the chapter opening in its room (`room`), its start folder an invented notes
// folder, with everyday asks rather than development (operator 2026-12-20).
// Hide's conversation holds yesterday's to-do list and its answer, and today's
// ask for a four-day Jeju trip, which its agent answered by opening a thread
// for that long work, which writes a file, one line under that answer, a
// session at work in it. The learner opens threads of their own: from a
// message of theirs or an answer of the bot's (`start: {conversation, item}`),
// each knowing the conversation up to that message, and with ⌘↵ from the
// conversation's box (`start: "new"`), whose words stand in the conversation
// with the thread's line under them. Its words are in the learner's language
// (`practice.bot-threads.world.*`). No agent runs and nothing leaves the
// page: the threads and the session are invented, and no price is named.

import type { DeskThreadCall } from "../../deskThreadCall";
import type { NodeUsage } from "../../generated/hided-ws";
import type { MessageKey } from "../../i18n/catalogs";
import { clientI18n } from "../../i18n/translator";
import { noticeItem } from "../../noticeStandIn";
import type { DeskBot, DeskBotPart, DeskItem, DeskJob, DeskSection, DeskThreadPage, DeskThreadRow } from "../../snapshot";
import type { CallAnswer } from "../../windowCall";
import type { CoreEvent, HideBotSections, PracticeWorld, WorldSnapshot } from "../world";
import { agent, applyDesk, BOT_AGENT, BOT_SELECTION, botWeek, deskBot, deskSnapshot, oneTabDesk, shellScreen, THREAD_PAGE, type DeskModel, type PracticePlace } from "./kit";

const PLACE: PracticePlace = { project: "notes", label: "notes", branch: "main" };
const PANE = "bot-threads-agent";
/** The bot whose room the chapter opens in: the default one. */
export const BOT = "hide";
const SESSION_PANE = "bot-threads-session";
const SESSION_JOB = `pane:${SESSION_PANE}`;
/** Hide's lasting conversation, and the thread its answer opened for the long work. */
export const TALK = 4_503_599_627_370_497;
const WORK = 2;
/** The conversation's items: yesterday's request and its answer, then today's request and the answer that opened `WORK`. */
export const ITEM = { earlier: 1, earlierReply: 2, request: 3, opens: 4 } as const;
/** The item the first words sent with ⌘↵ take in the conversation, and the number of the first thread the learner opens. */
const FIRST_APART_ITEM = 5;
const FIRST_STARTED = 3;
const MINUTE = 60_000;
const DAY = 24 * 60 * MINUTE;

/** This world's words in the learner's language. */
const say = (key: string) => clientI18n.t(`practice.bot-threads.world.${key}` as MessageKey) as string;

/**
 * A thread the learner opened: from the conversation's item `item` (`apart`: words ⌘↵ sent, which the core placed in the
 * conversation as that item), with its first words, when, and the intent its send was keyed by.
 */
type Started = { thread: number; item: number; apart: boolean; text: string; at: number; intent: string | null };

/** What the world can change: the workspace, when the chapter opened, and the threads the learner opened. */
export type BotThreadsModel = DeskModel & { openedAt: number; started: readonly Started[] };

/** Whether the learner opened a thread from Hide's answer about the trip and sent it its first words. */
export const fromAnswer = (model: BotThreadsModel) => model.started.some((one) => !one.apart && one.item === ITEM.opens);
/** Whether the learner sent words with ⌘↵, straight into a new thread of their own. */
export const sentApart = (model: BotThreadsModel) => model.started.some((one) => one.apart);

/** The one bot, Hide, its start folder the notes folder. */
const bots = (): DeskBot[] => [deskBot(BOT, "Hide", { default: true, project: { id: PLACE.project, name: PLACE.label, gone: false } })];

function initial(): BotThreadsModel {
  const desk = oneTabDesk({ id: PANE, title: say("pane"), agent: agent({ pane_id: PANE, identity_label: say("pane"), agent_kind: "claude", group: "done", mark: "done", status_code: "done", elapsed: "3m" }) });
  return { ...desk, openedAt: Date.now(), started: [] };
}

/** When each of the conversation's first items was said: yesterday's an hour apart, today's a few minutes before the chapter. */
function said(model: BotThreadsModel) {
  const yesterday = model.openedAt - DAY;
  return { earlier: yesterday, earlierReply: yesterday + MINUTE, request: model.openedAt - 12 * MINUTE, opens: model.openedAt - 11 * MINUTE };
}

/** This machine's usage read, for 개요's week line alone. */
const usage = (nowMs: number): NodeUsage => ({ node: "practice", agents: [], history: null, bots: [botWeek(BOT, nowMs)] });

/** Hide's lasting conversation as its row, read again whenever ⌘↵ placed words in it. */
function talk(model: BotThreadsModel): DeskThreadRow {
  const at = said(model);
  const apart = model.started.filter((one) => one.apart);
  const last = apart.at(-1)?.at ?? at.opens;
  return {
    number: TALK, bot: BOT, source: "conversation", opener: { kind: "operator" }, at_unix_ms: at.earlier, last_at_unix_ms: last, last_reply_at_unix_ms: at.opens, agent: "claude",
    title: "Hide", text: say("earlierPost"), text_cut: false, files: 0, attachments: [], preview: null, summary: null, replies: 2, sessions: 0, state: "done", wait: null,
    unread: false, mark: "quiet", mark_read: false, blocked: null, rev: 1 + apart.length, projects: [], running: 0, waiting_since_unix_ms: null, moved_at_unix_ms: last,
  };
}

/** The thread Hide's answer opened for the long work, its session planning the trip and writing it up. */
function work(model: BotThreadsModel): DeskThreadRow {
  const at = said(model).opens;
  return {
    number: WORK, bot: BOT, opener: { kind: "operator" }, origin: { conversation: TALK, item: ITEM.opens, opened_by: "bot", asked_in: "conversation" }, at_unix_ms: at, last_at_unix_ms: at + MINUTE, last_reply_at_unix_ms: at + MINUTE, agent: "claude",
    title: say("session"), text: say("told"), text_cut: false, files: 0, attachments: [], preview: { kind: "text", text: say("reply") }, summary: null,
    replies: 1, sessions: 1, running: 1, state: "working", wait: null, unread: false, mark: "going", mark_read: false, blocked: null, rev: 1,
    projects: [{ id: PLACE.project, label: PLACE.label, gone: false }],
    child_work: { sessions: [{ job: SESSION_JOB, pane_id: SESSION_PANE, title: say("session"), agent_kind: "claude", mark: "going", started_at_unix_ms: at }] }, waiting_since_unix_ms: null, moved_at_unix_ms: at + MINUTE,
  };
}

/** A thread the learner opened, its agent thinking about its first words. */
function startedRow(one: Started): DeskThreadRow {
  return {
    number: one.thread, bot: BOT, opener: { kind: "operator" }, origin: { conversation: TALK, item: one.item, opened_by: "operator", asked_in: "conversation" }, at_unix_ms: one.at, last_at_unix_ms: one.at, last_reply_at_unix_ms: one.at, agent: "claude",
    title: one.text, text: one.text, text_cut: false, files: 0, attachments: [], preview: null, summary: null,
    replies: 0, sessions: 0, state: "thinking", wait: null, unread: false, mark: "going", mark_read: false, blocked: null, rev: 1,
    projects: [{ id: PLACE.project, label: PLACE.label, gone: false }], running: 0, waiting_since_unix_ms: null, moved_at_unix_ms: one.at,
  };
}

/** The bot's threads, newest first: the learner's, then the one its answer opened. */
const rows = (model: BotThreadsModel): DeskThreadRow[] => [...model.started.map(startedRow).reverse(), work(model)];

/** Hide's 개요 part as the core composes it: its start folder, with the threads that went there. */
function parts(listed: readonly DeskThreadRow[]): DeskBotPart[] {
  const recent = listed.map((one) => ({ number: one.number, title: one.title, replies: one.replies, last_at_unix_ms: one.last_at_unix_ms }));
  return [{ project: { id: PLACE.project, label: PLACE.label, gone: false }, start: true, threads: listed.length, recent }];
}

/** The session the bot's thread started, as the core's card of it. */
function session(model: BotThreadsModel): DeskJob {
  return {
    id: SESSION_JOB, agent_id: null, pane_id: SESSION_PANE, title: say("session"), agent_kind: "claude", project: { workspace_id: PLACE.project, label: PLACE.label }, location: { kind: "checkout", label: PLACE.branch },
    state: "open", activity: "working", queue_position: null, now: say("sessionNow"), plan: null, question: null, summary: null, pull_requests: [], outputs: [], joined: false,
    reason: null, failure: null, ask: null, mark: "going", mark_read: false, machine: null, disconnected: false, changed_at_unix_ms: said(model).opens, read: true, mission: null, workers: [], thread: WORK, bot: BOT, outputs_more: false,
  };
}

function sections(model: BotThreadsModel): HideBotSections {
  const listed = rows(model);
  const card = session(model);
  const desk: DeskSection = {
    selection: BOT_SELECTION, agents: [BOT_AGENT],
    settings: { enabled: true, location: "desk", threads_cap: 4 },
    lane: { view_width: null, session_width: null },
    bots: bots().map((one) => (one.id === BOT ? { ...one, threads: listed.length, running: 1 } : one)), spoken_posts: false, bot_talk: false,
  };
  const working = listed.map((one) => one.number);
  return {
    desk,
    threads: {
      rows: listed, more: false, live_rows: [], live_more: 0, sweep_rev: 0, counts: { asking: 0, reads: 0, active: working.length }, asking: [], active: working, unread: false, asks: [], unreadable: false,
      bots: bots().map((one) => ({ bot: one.id, desk: TALK, listed: one.id === BOT ? listed.length : 0, opened: { room: one.id === BOT ? listed.length : 0, automation: 0, outside: 0 }, outside: [], outside_unread: false, rows_rev: 1 + model.started.length, conversation: one.id === BOT ? talk(model) : null, unread: false, turn: false, counts: { asking: 0, reads: 0, active: one.id === BOT ? working.length : 0 }, more: false, parts: one.id === BOT ? parts(listed) : [] })), sources: [], resting: [], reads: [],
    },
    jobs: { jobs: [card], workers: [], named: [], records: [], moved: [], glance: { sessions: [SESSION_PANE], files: [], bot_files_more: {} } },
    mentions: { sessions: [], projects: [{ id: PLACE.project, name: PLACE.label, sessions: [] }], threads: listed.map((one) => ({ number: one.number, bot: BOT, title: one.title, text: one.text, state: one.state })) },
  };
}

/** What the bot said at `at_ms`, with the session its words name. */
const answer = (id: number, text: string, at_ms: number, card: DeskJob | null = null): DeskItem => ({
  kind: "reply", id, agent: "claude", text, at_ms, state: "done", thought_ms: null, mentions: card ? [{ pane_id: SESSION_PANE, name: card.title, agent_kind: "claude", mark: "going" }] : [], missions: [], steps: {},
});

const message = (item: number, text: string, at: number) => ({ item, text, author: { kind: "operator" as const }, mentions: [], attachments: [], at_unix_ms: at });
const BOT_AUTHOR = () => ({ kind: "bot" as const, id: BOT, name: "Hide" });
const MINE = { kind: "operator" as const };

/** The conversation's item `item` as a thread started from it quotes it, with who said it. */
function quoted(model: BotThreadsModel, item: number) {
  const at = said(model);
  const apart = model.started.find((one) => one.apart && one.item === item);
  if (apart) return { ...message(item, apart.text, apart.at), author: MINE, agent: null };
  if (item === ITEM.earlier) return { ...message(item, say("earlierPost"), at.earlier), author: MINE, agent: null };
  if (item === ITEM.earlierReply) return { ...message(item, say("earlierReply"), at.earlierReply), author: BOT_AUTHOR(), agent: "claude" as const };
  if (item === ITEM.request) return { ...message(item, say("request"), at.request), author: MINE, agent: null };
  return { ...message(item, say("opens"), at.opens), author: BOT_AUTHOR(), agent: "claude" as const };
}

/** The conversation's page, or a thread's, as `read` answers it: the first message as the head, never among the items. */
function page(model: BotThreadsModel, thread: number): DeskThreadPage | null {
  const at = said(model);
  if (thread === TALK) {
    return {
      ...THREAD_PAGE, row: talk(model), head: message(ITEM.earlier, say("earlierPost"), at.earlier), spawned: [], cards: [],
      items: [
        answer(ITEM.earlierReply, say("earlierReply"), at.earlierReply),
        { kind: "user", id: ITEM.request, text: say("request"), at_ms: at.request, mentions: [] },
        answer(ITEM.opens, say("opens"), at.opens),
        ...model.started.filter((one) => one.apart).map((one): DeskItem => ({ kind: "user", id: one.item, text: one.text, at_ms: one.at, mentions: [] })),
      ],
    };
  }
  if (thread === WORK) {
    const card = session(model);
    return {
      ...THREAD_PAGE, row: work(model), head: { ...message(1, say("told"), at.opens), author: BOT_AUTHOR() }, start: quoted(model, ITEM.opens),
      items: [answer(2, say("reply"), at.opens + MINUTE, card)], spawned: [{ job_id: card.id, pane_id: SESSION_PANE, card }], cards: [card],
    };
  }
  const one = model.started.find((row) => row.thread === thread);
  if (!one) return null;
  // Words sent with ⌘↵ are the thread's start and its first message at once; words sent from a message follow its quote.
  const head = one.apart ? { ...message(one.item, one.text, one.at), is_start: true as const } : message(1, one.text, one.at);
  return { ...THREAD_PAGE, row: startedRow(one), head, start: quoted(model, one.item), items: [], spawned: [], cards: [] };
}

const refused = (code: string): CallAnswer<unknown> => ({ ok: false, code });

/** The items of Hide's conversation a thread can start from. */
function items(model: BotThreadsModel): number[] {
  return [...Object.values(ITEM), ...model.started.filter((one) => one.apart).map((one) => one.item)];
}

/**
 * A new thread's send, answered as the core does: a key sent again returns its thread without another send, an empty
 * message under an unused key is refused as `message_size` (the window's receipt ask), and words from a message of the
 * conversation or with ⌘↵ open a thread of their own.
 */
function start(model: BotThreadsModel, send: Extract<DeskThreadCall, { send: unknown }>["send"]): { model: BotThreadsModel | null; answer: CallAnswer<unknown> } {
  const again = send.intent ? model.started.find((one) => one.intent === send.intent) : undefined;
  if (again) return { model: null, answer: { ok: true, value: { thread: again.thread } } };
  if (send.text.trim() === "") return { model: null, answer: refused("message_size") };
  const apart = send.start === "new";
  if (!apart && (typeof send.start !== "object" || send.start.conversation !== TALK || !items(model).includes(send.start.item))) return { model: null, answer: refused("desk_thread_gone") };
  const thread = FIRST_STARTED + model.started.length;
  const item = apart ? FIRST_APART_ITEM + model.started.filter((one) => one.apart).length : (send.start as { item: number }).item;
  const started: Started = { thread, item, apart, text: send.text, at: Date.now(), intent: send.intent ?? null };
  return { model: { ...model, started: [...model.started, started] }, answer: { ok: true, value: { thread } } };
}

/** Hide Bot's calls, answered as the core would: new threads opened in Hide's room, its conversation or a thread read; nothing else is sent here. */
function call(model: BotThreadsModel, asked: DeskThreadCall): { model: BotThreadsModel | null; answer: CallAnswer<unknown> } {
  if ("send" in asked) {
    if (asked.send.bot !== BOT || asked.send.start === undefined) return { model: null, answer: refused("desk_thread_unavailable") };
    return start(model, asked.send);
  }
  if ("read" in asked) {
    const read = "thread" in asked.read ? page(model, asked.read.thread) : null;
    return { model: null, answer: read ? { ok: true, value: read } : refused("desk_thread_gone") };
  }
  if ("list" in asked) return { model: null, answer: { ok: true, value: { rows: [], more: false } } };
  return { model: null, answer: refused("desk_thread_unavailable") };
}

function apply(model: BotThreadsModel, event: CoreEvent): BotThreadsModel | null {
  const desk = applyDesk(model, event);
  return desk ? { ...model, ...desk } : null;
}

function snapshot(model: BotThreadsModel, nowMs: number): WorldSnapshot {
  // Hide's threads at work stand on the core's notice list: its tile's working dot.
  const working = rows(model).map((one) => noticeItem("bot_thread_working", { kind: "bot", device: "local", bot: BOT, thread: one.number }, "working"));
  return { ...deskSnapshot([{ place: PLACE, model }], PLACE.project, nowMs), usage: usage(nowMs), hideBot: sections(model), notices: working };
}

export const BOT_THREADS_WORLD: PracticeWorld<BotThreadsModel> = {
  initial,
  apply,
  snapshot,
  panes: (model) => model.panes.map((pane) => pane.id),
  screen: () => `${shellScreen(PLACE)}\r\n`,
  desk: call,
  room: BOT,
};
