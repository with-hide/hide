// The bot automation flow's world (mission-169, round-3): a day with Hide, the default bot, as the learner's personal
// assistant. One invented folder, and Hide Bot on with its default bot alone, the chapter opening in its room (`room`), its
// start folder that folder and its last seven days counted. Hide already looks at two things for the learner: yesterday's
// daily look at a Jeju flight's fare, made outright under its answer, and this morning's one look at a course's question
// board; so the room opens on its answer telling both runs' results, each run's thread line under it
// (`automation_threads`). What the learner asks (`send`) its agent answers a moment later, by the order the asks come: a
// daily job as a card to register (a draft, `automation_drafts`, registered by `automation_call` `add` naming it), after
// which the bot asks one question in the conversation; an hourly look at the fare that ends once it is under 100,000 won
// (an end condition each run's bot checks) and a call for tomorrow 09:00, each made outright under the answer. The morning comes when the learner reaches that step (`enter`): the call's thread rings at once with Hide's own
// two answers, and `했어` ends it. Every word is in the learner's language
// (`practice.automation.world.*`), since the What's new window's automation highlight opens this chapter. No agent runs
// and nothing leaves the page: the fares, the board's questions and the papers are invented.

import type { AutomationCall, CallAnswer } from "../../automationCall";
import type { DeskThreadCall } from "../../deskThreadCall";
import type { NodeUsage } from "../../generated/hided-ws";
import type { MessageKey } from "../../i18n/catalogs";
import { clientI18n } from "../../i18n/translator";
import { noticeItem } from "../../noticeStandIn";
import type { Automation, AutomationDraftCard, AutomationMethod, AutomationSchedule, DeskBot, DeskBotPart, DeskCheck, DeskItem, DeskSection, DeskThreadAsk, DeskThreadPage, DeskThreadRow } from "../../snapshot";
import type { CoreEvent, HideBotSections, PracticeWorld, WorldSnapshot } from "../world";
import { agent, applyDesk, BOT_AGENT, BOT_SELECTION, botWeek, deskBot, deskSnapshot, oneTabDesk, shellScreen, THREAD_PAGE, type DeskModel, type PracticePlace } from "./kit";

const PLACE: PracticePlace = { project: "notes", label: "notes", branch: "main" };
const PANE = "automation-agent";
/** The bot whose room the chapter opens in: Hide, the default bot. */
export const BOT = "hide";
/** Hide's lasting conversation, numbered past every thread as the core numbers it. */
export const TALK = 4_503_599_627_370_497;
/** The automations' threads: the fare's daily look, the board's one look, and the call once it rings. */
export const THREAD = { fare: 2, board: 3, call: 4 } as const;
/** The automations: the two Hide already has, then the three the learner hands over. */
export const AUTOMATION = { fare: "jeju-fare", board: "board-look", daily: "board-daily", wait: "jeju-under-100k", call: "tax-papers" } as const;
/** The conversation's items, in the order they come. */
export const ITEM = { fareAsk: 1, fareMade: 2, told: 3, dailyAsk: 4, dailyCard: 5, question: 6, answer: 7, answered: 8, waitAsk: 9, waitMade: 10, callAsk: 11, callMade: 12 } as const;
/** The call's own question in its thread. */
export const CALL_ITEM = 2;
/** How long the bot's agent takes to answer the learner. */
const REPLIES_AFTER_MS = 1_500;
/** Told to the world when the bot answers, and when the morning step comes up, which rings the call. */
export const REPLIES = "practice_automation_replies";
export const MORNING = "practice_morning";
const MINUTE = 60_000;
const DAY = 24 * 60 * MINUTE;

/** This world's words in the learner's language. */
const say = (key: string) => clientI18n.t(`practice.automation.world.${key}` as MessageKey) as string;

/** What the learner asks, by the order the asks come: a daily job, a wait on a fare, a call tomorrow. */
export const ASKS = ["daily", "wait", "call"] as const;
type Ask = (typeof ASKS)[number];
/** One thing the learner said: its words, when, and whether the bot answered it. */
type Said = { text: string; at: number; answered: boolean };

export type AutomationModel = DeskModel & {
  openedAt: number;
  said: Partial<Record<Ask, Said>>;
  /** When the daily card was registered; the bot's question comes with it. */
  registered: number | null;
  /** The choice the learner picked for the bot's question, and when. */
  picked: { choice: number; at: number } | null;
  /** When the call rang, the morning come, and when the learner answered it. */
  rang: number | null;
  done: number | null;
};

const asked = (model: AutomationModel, ask: Ask) => model.said[ask] ?? null;
const answered = (model: AutomationModel, ask: Ask) => asked(model, ask)?.answered === true;
const answeredAt = (model: AutomationModel, ask: Ask) => (asked(model, ask)?.at ?? 0) + REPLIES_AFTER_MS;

/** Whether the bot answered the daily job with its card. */
export const dailyCard = (model: AutomationModel) => answered(model, "daily");
/** Whether the daily card was registered. */
export const registered = (model: AutomationModel) => model.registered !== null;
/** Whether the learner answered the bot's question. */
export const picked = (model: AutomationModel) => model.picked !== null;
/** Whether the bot made the wait on the fare, and the call. */
export const waitMade = (model: AutomationModel) => answered(model, "wait");
export const callMade = (model: AutomationModel) => answered(model, "call");
/** Whether the call rings, and whether the learner answered it. */
export const ringing = (model: AutomationModel) => model.rang !== null;
export const called = (model: AutomationModel) => model.done !== null;

function initial(): AutomationModel {
  const desk = oneTabDesk({ id: PANE, title: "Read the project", agent: agent({ pane_id: PANE, identity_label: "Read the project", agent_kind: "claude", group: "done", mark: "done", status_code: "done", elapsed: "3m" }) });
  return { ...desk, openedAt: Date.now(), said: {}, registered: null, picked: null, rang: null, done: null };
}

/** Yesterday's ask, and today's report of both runs a few minutes before the chapter opened. */
const yesterday = (model: AutomationModel) => model.openedAt - DAY;
const toldAt = (model: AutomationModel) => model.openedAt - 5 * MINUTE;

/** How many times the conversation and its threads changed, which the window re-reads its pages by. */
function rev(model: AutomationModel): number {
  const said = ASKS.reduce((sum, ask) => sum + (asked(model, ask) ? 1 : 0) + (answered(model, ask) ? 1 : 0), 0);
  return 1 + said + [model.registered, model.picked, model.rang, model.done].filter((one) => one !== null).length;
}

/** `at`'s date on the learner's own clock. */
function dayOf(at: number): string {
  const day = new Date(at);
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${day.getFullYear()}-${pad(day.getMonth() + 1)}-${pad(day.getDate())}`;
}

/** Tomorrow's date and 09:00 on the learner's own clock, the call's time. */
function tomorrowNine(nowMs: number): { date: string; at: number } {
  const at = new Date(nowMs);
  at.setDate(at.getDate() + 1);
  at.setHours(9, 0, 0, 0);
  return { date: dayOf(at.getTime()), at: at.getTime() };
}

/** The next full hour on the learner's own clock after `nowMs`. */
function nextHour(nowMs: number): number {
  const at = new Date(nowMs);
  at.setMinutes(0, 0, 0);
  return at.getTime() + 60 * MINUTE;
}

/** The next `hour`:00 on the learner's own clock after `nowMs`: tomorrow's once today's has gone. */
export function nextAt(hour: number, nowMs: number): number {
  const at = new Date(nowMs);
  at.setHours(hour, 0, 0, 0);
  if (at.getTime() <= nowMs) at.setDate(at.getDate() + 1);
  return at.getTime();
}

const daily = (time: string) => ({ kind: "daily", time }) as const;
/** The fare's look every hour, which ends once a run reports the fare under 100,000 won. */
const HOURLY: AutomationSchedule = { kind: "every_hours", hours: 1, time: "00:00" };
const once = (date: string, time: string): AutomationSchedule => ({ kind: "once", date, time });

const dailyMethod = (): AutomationMethod => ({ line: say("dailyMethod"), steps: [say("dailyStep1"), say("dailyStep2")], miss: say("dailyMiss") });

/** The card the bot's answer to the daily job holds: every line filled, so 등록 is one press. */
const draft = (): AutomationDraftCard => ({ name: say("dailyName"), task: say("dailyTask"), bot: { id: BOT }, schedule: daily("09:00"), notify: "found", method: dailyMethod() });

/** The bots: Hide, the default bot, alone. */
const bots = (model: AutomationModel): DeskBot[] => [
  deskBot(BOT, "Hide", { default: true, project: { id: PLACE.project, name: PLACE.label, gone: false }, threads: rows(model).length, running: 0 }),
];

/** Hide's lasting conversation as its row: thinking while an ask waits for its answer. */
function talk(model: AutomationModel): DeskThreadRow {
  const thinking = ASKS.some((ask) => asked(model, ask) && !answered(model, ask));
  const times = [toldAt(model), model.picked?.at ?? 0, ...ASKS.flatMap((ask) => { const one = asked(model, ask); return one ? [one.at, ...(one.answered ? [answeredAt(model, ask)] : [])] : []; })];
  const last = Math.max(...times);
  return {
    number: TALK, bot: BOT, source: "conversation", opener: { kind: "operator" }, at_unix_ms: yesterday(model), last_at_unix_ms: last, last_reply_at_unix_ms: last, agent: "claude",
    title: "Hide", text: say("fareAsk"), text_cut: false, files: 0, attachments: [], preview: null, summary: null, replies: 2, sessions: 0, state: thinking ? "thinking" : "done", wait: null,
    unread: false, mark: thinking ? "going" : "quiet", mark_read: false, blocked: null, rev: rev(model), projects: [], running: 0, waiting_since_unix_ms: null, moved_at_unix_ms: last,
  };
}

/** A thread an automation's runs go in: its row as the core lists it. */
function threadRow(model: AutomationModel, number: number, id: string, name: string, at: number, part: Partial<DeskThreadRow>): DeskThreadRow {
  return {
    number, bot: BOT, opener: { kind: "automation", id, name, day: "" }, at_unix_ms: at, last_at_unix_ms: at, last_reply_at_unix_ms: at, agent: "claude",
    title: name, text: name, text_cut: false, files: 0, attachments: [], preview: null, summary: null, replies: 1, sessions: 0, state: "done", wait: null,
    unread: false, mark: "quiet", mark_read: false, blocked: null, rev: rev(model), projects: [{ id: PLACE.project, label: PLACE.label, gone: false }], running: 0, waiting_since_unix_ms: null, moved_at_unix_ms: at, ...part,
  };
}

/** The threads: the fare's daily look (its line under the answer that made it), the board's one look, and the call once it rang. */
function rows(model: AutomationModel): DeskThreadRow[] {
  const at = toldAt(model);
  const fare = threadRow(model, THREAD.fare, AUTOMATION.fare, say("fareName"), at, { origin: { conversation: TALK, item: ITEM.fareMade, opened_by: "bot", asked_in: "conversation" }, summary: say("fareNote") });
  const board = threadRow(model, THREAD.board, AUTOMATION.board, say("boardName"), at, { summary: say("boardNote") });
  if (model.rang === null) return [fare, board];
  const call = threadRow(model, THREAD.call, AUTOMATION.call, say("callName"), model.rang, {
    origin: { conversation: TALK, item: ITEM.callMade, opened_by: "bot", asked_in: "conversation" },
    ...(model.done === null ? { state: "asking" as const, mark: "turn" as const } : { last_at_unix_ms: model.done, replies: 2 }),
  });
  return [fare, board, call];
}

/** The call's two answers, which are Hide's own. */
const callChoices = () => [say("callDone"), say("callAgain")];

/** The call's question while it rings, as the core lists a thread's ask. */
function callAsk(model: AutomationModel): DeskThreadAsk | null {
  if (model.rang === null || model.done !== null) return null;
  return { id: `desk:${THREAD.call}:${CALL_ITEM}`, thread: THREAD.call, bot: BOT, title: say("callName"), since_unix_ms: model.rang, ask: { kind: "question", line: say("callRing") }, menu: { replies: 0, unread: false, running: 0 } };
}

/** What waits on the learner over Hide's box, as the core lists it: the bot's own question, then the call while it rings. */
export function checks(model: AutomationModel): DeskCheck[] {
  const list: DeskCheck[] = [];
  if (model.registered !== null && !model.picked) {
    list.push({ id: `desk:${TALK}:${ITEM.question}`, thread: TALK, title: "Hide", since_unix_ms: model.registered, folds: true, what: { kind: "question", question: say("question"), choices: questionChoices(), item: ITEM.question, writes: true } });
  }
  const call = callAsk(model);
  if (call) {
    list.push({ id: call.id, thread: call.thread, title: call.title, since_unix_ms: call.since_unix_ms, folds: true, automation: true, what: { kind: "question", question: say("callRing"), choices: callChoices(), item: CALL_ITEM, writes: false } });
  }
  return list;
}

/** Hide's 개요 part as the core composes it: its start folder, with the threads that went there. */
function parts(listed: readonly DeskThreadRow[]): DeskBotPart[] {
  const recent = [...listed].reverse().map((one) => ({ number: one.number, title: one.title, replies: one.replies, last_at_unix_ms: one.last_at_unix_ms }));
  return [{ project: { id: PLACE.project, label: PLACE.label, gone: false }, start: true, threads: listed.length, recent }];
}

/** An automation of Hide's as the core's `automations` section lists it. */
function automation(id: string, name: string, task: string, schedule: AutomationSchedule, part: Partial<Automation>): Automation {
  return { id, name, task, schedule, reads_as: schedule, next_run_at_unix_ms: null, agent: { kind: "claude" }, bot: { id: BOT }, running: false, done: false, unseen: 0, records: [], notify: "found", ...part };
}

/** The automations: the two Hide has from the start, then each one the learner handed over, as it stands now. */
function automations(model: AutomationModel, nowMs: number): Automation[] {
  const at = toldAt(model);
  const list = [
    automation(AUTOMATION.fare, say("fareName"), say("fareTask"), daily("08:00"), { origin: { thread: TALK, item: ITEM.fareMade }, next_run_at_unix_ms: nextAt(8, nowMs), thread: { number: THREAD.fare, bot: BOT, state: "done" }, outcomes: { last: { at_unix_ms: at, outcome: "found", note: say("fareNote") }, found_at_unix_ms: at } }),
    automation(AUTOMATION.board, say("boardName"), say("boardTask"), once(dayOf(at), "08:00"), { done: true, ended_at_unix_ms: at, thread: { number: THREAD.board, bot: BOT, state: "done" }, outcomes: { last: { at_unix_ms: at, outcome: "found", note: say("boardNote") }, found_at_unix_ms: at } }),
  ];
  if (model.registered !== null) list.push(automation(AUTOMATION.daily, say("dailyName"), say("dailyTask"), daily("09:00"), { origin: { thread: TALK, item: ITEM.dailyCard, draft: 0 }, method: dailyMethod(), next_run_at_unix_ms: nextAt(9, nowMs) }));
  if (waitMade(model)) list.push(automation(AUTOMATION.wait, say("waitName"), say("waitTask"), HOURLY, { origin: { thread: TALK, item: ITEM.waitMade }, until: { done: say("waitUntil") }, method: { line: say("waitMethod") }, next_run_at_unix_ms: nextHour(nowMs) }));
  const call = asked(model, "call");
  if (call?.answered) {
    const nine = tomorrowNine(call.at);
    const ask = model.done === null ? { ask: { item: CALL_ITEM, question: say("callRing"), choices: callChoices(), at_ms: model.rang ?? 0, call: true } } : {};
    list.push(automation(AUTOMATION.call, say("callName"), say("callTask"), once(nine.date, "09:00"), {
      notify: "call", origin: { thread: TALK, item: ITEM.callMade }, next_run_at_unix_ms: model.rang === null ? nine.at : null,
      ...(model.rang !== null ? { thread: { number: THREAD.call, bot: BOT, state: model.done === null ? ("asking" as const) : ("done" as const), ...ask } } : {}),
      ...(model.done !== null ? { ended_at_unix_ms: model.done, done: true, outcomes: { last: { at_unix_ms: model.done, outcome: "done" as const } } } : {}),
    }));
  }
  return list;
}

function sections(model: AutomationModel): HideBotSections {
  const listed = rows(model);
  const ask = callAsk(model);
  const desk: DeskSection = { selection: BOT_SELECTION, agents: [BOT_AGENT], settings: { enabled: true, location: "desk", threads_cap: 4 }, lane: { view_width: null, session_width: null }, bots: bots(model), spoken_posts: false, bot_talk: false };
  const asking = ask ? [ask.thread] : [];
  return {
    desk,
    threads: {
      rows: listed, more: false, live_rows: [], live_more: 0, sweep_rev: 0, counts: { asking: asking.length, reads: 0, active: 0 }, asking, active: [], unread: false, asks: ask ? [ask] : [], unreadable: false,
      bots: bots(model).map((one) => ({ bot: one.id, desk: TALK, listed: one.id === BOT ? listed.length : 0, opened: { room: one.id === BOT ? listed.length : 0, automation: 0, outside: 0 }, outside: [], outside_unread: false, checks: one.id === BOT ? checks(model) : [], rows_rev: rev(model), conversation: one.id === BOT ? talk(model) : null, unread: false, turn: one.id === BOT && asking.length > 0, counts: { asking: one.id === BOT ? asking.length : 0, reads: 0, active: 0 }, more: false, parts: one.id === BOT ? parts(listed) : [] })), sources: [], resting: [], reads: [],
    },
    jobs: { jobs: [], workers: [], named: [], records: [], moved: [], glance: { sessions: [], files: [], bot_files_more: {} } },
    mentions: { sessions: [], projects: [{ id: PLACE.project, name: PLACE.label, sessions: [] }], threads: listed.map((one) => ({ number: one.number, bot: BOT, title: one.title, text: one.text, state: one.state })) },
  };
}

/** What the bot said at `at_ms`, with the cards or the runs it tells. */
const reply = (id: number, text: string, at_ms: number, part: Partial<Extract<DeskItem, { kind: "reply" }>> = {}): DeskItem => ({ kind: "reply", id, agent: "claude", text, at_ms, state: "done", thought_ms: null, mentions: [], missions: [], steps: {}, ...part });
const user = (id: number, text: string, at_ms: number): DeskItem => ({ kind: "user", id, text, at_ms, mentions: [] });
const message = (item: number, text: string, at: number) => ({ item, text, author: { kind: "operator" as const }, mentions: [], attachments: [], at_unix_ms: at });
/** A run's own message in its automation's thread. */
const run = (id: number, automationId: string, name: string, task: string, at: number, outcome: { outcome: "found" | "done"; note: string } | null): DeskItem => ({
  kind: "user", id, text: task, at_ms: at, mentions: [], attachments: [], author: { kind: "automation", id: automationId, name, day: "", run: { number: 1, ...(outcome ?? {}) } },
});

/** The bot's question's two answers. */
const questionChoices = () => [say("questionList"), say("questionDraft")];

/** The conversation's items as far as the day has come. */
function talkItems(model: AutomationModel): DeskItem[] {
  const items: DeskItem[] = [reply(ITEM.fareMade, say("fareMade"), yesterday(model) + MINUTE), reply(ITEM.told, say("told"), toldAt(model), { automation_threads: [THREAD.fare, THREAD.board] })];
  const dailyAsk = asked(model, "daily");
  if (dailyAsk) items.push(user(ITEM.dailyAsk, dailyAsk.text, dailyAsk.at));
  if (dailyAsk?.answered) items.push(reply(ITEM.dailyCard, say("dailyCard"), answeredAt(model, "daily"), { automation_drafts: [draft()] }));
  if (model.registered !== null) {
    const choices = questionChoices();
    const answer = model.picked ? { choice: model.picked.choice, text: choices[model.picked.choice]!, at_ms: model.picked.at, message: ITEM.answer } : null;
    items.push({ kind: "ask", id: ITEM.question, question: say("question"), choices, session: null, at_ms: model.registered, answer });
  }
  if (model.picked) items.push(user(ITEM.answer, questionChoices()[model.picked.choice]!, model.picked.at), reply(ITEM.answered, say("questionThanks"), model.picked.at + 1));
  for (const [ask, said, made, words] of [["wait", ITEM.waitAsk, ITEM.waitMade, "waitMade"], ["call", ITEM.callAsk, ITEM.callMade, "callMade"]] as const) {
    const one = asked(model, ask);
    if (one) items.push(user(said, one.text, one.at));
    if (one?.answered) items.push(reply(made, say(words), answeredAt(model, ask)));
  }
  return items.sort((a, b) => a.id - b.id);
}

/** The conversation's page, or a thread's, as `read` answers it: the first message as the head, never among the items. */
function page(model: AutomationModel, number: number): DeskThreadPage | null {
  if (number === TALK) {
    const row = talk(model);
    return { ...THREAD_PAGE, row, head: message(ITEM.fareAsk, say("fareAsk"), yesterday(model)), spawned: [], cards: [], items: talkItems(model) };
  }
  const row = rows(model).find((one) => one.number === number);
  if (!row) return null;
  const head = { ...message(1, "", row.at_unix_ms), is_start: true as const };
  const frame = { ...THREAD_PAGE, row, head, spawned: [], cards: [] };
  if (number === THREAD.fare) return { ...frame, items: [run(1, AUTOMATION.fare, say("fareName"), say("fareTask"), row.at_unix_ms, { outcome: "found", note: say("fareNote") }), reply(2, say("fareReport"), row.at_unix_ms + 1)] };
  if (number === THREAD.board) return { ...frame, items: [run(1, AUTOMATION.board, say("boardName"), say("boardTask"), row.at_unix_ms, { outcome: "found", note: say("boardNote") }), reply(2, say("boardReport"), row.at_unix_ms + 1)] };
  const choices = callChoices();
  const answer = model.done !== null ? { choice: 0, text: choices[0]!, at_ms: model.done, message: 3 } : null;
  return {
    ...frame,
    items: [
      run(1, AUTOMATION.call, say("callName"), say("callTask"), row.at_unix_ms, null),
      { kind: "ask", id: CALL_ITEM, question: say("callRing"), choices, session: null, at_ms: row.at_unix_ms, answer },
      ...(model.done !== null ? [user(3, choices[0]!, model.done)] : []),
    ],
  };
}

const refused = (code: string): CallAnswer<unknown> => ({ ok: false, code });

/** Hide Bot's calls, answered as the core would: words to Hide, an answer to its question or to the call, a page read. */
function desk(model: AutomationModel, call: DeskThreadCall): { model: AutomationModel | null; answer: CallAnswer<unknown> } {
  if ("send" in call) {
    const { send } = call;
    // An answer to the bot's question in the conversation.
    if (send.thread === TALK && send.ask === ITEM.question && model.registered !== null && !model.picked) {
      const choice = send.text === say("questionDraft") ? 1 : 0;
      return { model: { ...model, picked: { choice, at: Date.now() } }, answer: { ok: true, value: { thread: TALK } } };
    }
    // `했어` on the call: Hide's own answer, which ends it.
    if (send.thread === THREAD.call && send.ask === CALL_ITEM && ringing(model) && !called(model) && send.text === say("callDone")) {
      return { model: { ...model, done: Date.now() }, answer: { ok: true, value: { thread: THREAD.call } } };
    }
    // Words to Hide in its conversation: the next ask of the day, once the one before was answered.
    const next = ASKS.find((ask) => !asked(model, ask));
    const before = next ? ASKS[ASKS.indexOf(next) - 1] : undefined;
    if (send.thread !== undefined || send.bot !== BOT || !next || (before && !answered(model, before))) return { model: null, answer: refused("desk_thread_unavailable") };
    return { model: { ...model, said: { ...model.said, [next]: { text: send.text, at: Date.now(), answered: false } } }, answer: { ok: true, value: { thread: TALK } } };
  }
  if ("read" in call) {
    const read = "thread" in call.read ? page(model, call.read.thread) : null;
    return { model: null, answer: read ? { ok: true, value: read } : refused("desk_thread_gone") };
  }
  if ("list" in call) return { model: null, answer: { ok: true, value: { rows: [], more: false } } };
  return { model: null, answer: refused("desk_thread_unavailable") };
}

/** The daily card's register, as the core answers it; the practice has no form, so every other automation call is refused. */
function register(model: AutomationModel, call: AutomationCall): { model: AutomationModel | null; answer: CallAnswer<unknown> } {
  if (call.call !== "add" || !call.card) return { model: null, answer: refused("automations_unavailable") };
  const { card } = call;
  if (card.thread !== TALK || card.item !== ITEM.dailyCard || card.draft !== 0 || !dailyCard(model)) return { model: null, answer: refused("automation_card_unknown") };
  const made = { id: AUTOMATION.daily, name: say("dailyName"), bot: BOT, next_run_at_unix_ms: nextAt(9, Date.now()) };
  return { model: model.registered === null ? { ...model, registered: Date.now() } : null, answer: { ok: true, value: made } };
}

function apply(model: AutomationModel, event: CoreEvent): AutomationModel | null {
  switch (event.kind) {
    case REPLIES: {
      const waiting = ASKS.find((ask) => asked(model, ask) && !answered(model, ask));
      return waiting ? { ...model, said: { ...model.said, [waiting]: { ...model.said[waiting]!, answered: true } } } : null;
    }
    case MORNING:
      return callMade(model) && model.rang === null ? { ...model, rang: Date.now() } : null;
  }
  const changed = applyDesk(model, event);
  return changed ? { ...model, ...changed } : null;
}

/** The world's own beat: the bot's answer a moment after the words. */
function later(model: AutomationModel): { at: number; event: CoreEvent } | null {
  const waiting = ASKS.map((ask) => asked(model, ask)).find((one) => one && !one.answered);
  return waiting ? { at: waiting.at + REPLIES_AFTER_MS, event: { kind: REPLIES, payload: {} } } : null;
}

/** This machine's usage read, for 개요's week line alone. */
const usage = (nowMs: number): NodeUsage => ({ node: "practice", agents: [], history: null, bots: [botWeek(BOT, nowMs)] });

function snapshot(model: AutomationModel, nowMs: number): WorldSnapshot {
  // Hide thinking in its conversation stands on the core's notice list: its tile's working dot.
  const working = talk(model).state === "thinking" ? [noticeItem("bot_thread_working", { kind: "bot", device: "local", bot: BOT, thread: TALK }, "working")] : [];
  return { ...deskSnapshot([{ place: PLACE, model }], PLACE.project, nowMs), usage: usage(nowMs), hideBot: sections(model), automations: { items: automations(model, nowMs), unseen: 0 }, notices: working };
}

export const AUTOMATION_WORLD: PracticeWorld<AutomationModel> = {
  initial,
  apply,
  snapshot,
  panes: (model) => model.panes.map((pane) => pane.id),
  screen: () => `${shellScreen(PLACE)}\r\n> Read the project.\r\nI read the project.\r\n`,
  desk,
  call: register,
  later,
  room: BOT,
};
