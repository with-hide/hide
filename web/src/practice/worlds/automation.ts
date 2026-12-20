// The bot automation flow's world (mission-169, round-3): one invented project, and Hide Bot on with two bots, Hide and
// 개발, the chapter opening in 개발's room (`room`), its start folder that project and its last seven days counted, so 개요
// asks for nothing. Its conversation holds yesterday's request and its answer, so it opens as a room at work.
// What the learner asks there (`send`) its agent thinks about and, a few seconds later, answers with an automation's
// card (a draft, `automation_drafts`), which the learner registers (`automation_call` `add` naming that card); the
// automation then stands in the 자동화 tab, its next run tomorrow at 09:00. The morning is the world's own beat (`later`),
// begun when the learner comes to that step (`enter`), or at once by `지금 한 번 해보기`: the run posts in the automation's one
// thread, reads the project's new issues, reports what it found there, and the main conversation's answer tells it, the
// thread's line under it. Its words are in the learner's language (`practice.automation.world.*`), since the What's new
// window's automation highlight opens this chapter. No agent runs and nothing leaves the page: the issues are invented.

import type { AutomationCall, CallAnswer } from "../../automationCall";
import type { DeskThreadCall } from "../../deskThreadCall";
import type { NodeUsage } from "../../generated/hided-ws";
import type { MessageKey } from "../../i18n/catalogs";
import { clientI18n } from "../../i18n/translator";
import { noticeItem } from "../../noticeStandIn";
import type { Automation, AutomationDraftCard, AutomationMethod, AutomationNotify, AutomationUntil, DeskBot, DeskBotPart, DeskItem, DeskSection, DeskThreadPage, DeskThreadRow } from "../../snapshot";
import type { CoreEvent, HideBotSections, PracticeWorld, WorldSnapshot } from "../world";
import { agent, applyDesk, BOT_AGENT, BOT_SELECTION, botWeek, deskBot, deskSnapshot, oneTabDesk, shellScreen, THREAD_PAGE, type DeskModel, type PracticePlace } from "./kit";

const PLACE: PracticePlace = { project: "web-shop", label: "web-shop", branch: "main" };
const PANE = "automation-agent";
/** The bot whose room the chapter opens in, and the automation the learner registers there. */
export const DEV = "dev";
export const AUTOMATION_ID = "new-issues";
/** 개발's lasting conversation, numbered past every thread as the core numbers it, and the automation's one thread. */
export const TALK = 4_503_599_627_370_497;
export const RUN_THREAD = 2;
/** The conversation's items: yesterday's request and its answer, the learner's words, the answer with the card, and the answer that tells the run. */
export const ITEM = { earlier: 1, earlierReply: 2, post: 3, card: 4, told: 5 } as const;
/** The run's items in its thread: the run's own message, then its report. */
const RUN_ITEM = { run: 2, report: 3 } as const;
/** How long after the learner's words the bot's agent answers with the card. */
const REPLIES_AFTER_MS = 2_500;
/** How long the night lasts once the learner comes to the morning, and how long the run reads the issues. */
export const NIGHT_MS = 1_200;
export const RUN_MS = 2_400;
/** Told to the world when the bot's agent answers, when the morning step comes up, and at the run's start and end. */
export const REPLIES = "practice_automation_replies";
export const NIGHT = "practice_night";
const RUN_STARTS = "practice_run_starts";
const RUN_ENDS = "practice_run_ends";
const MINUTE = 60_000;
const DAY = 24 * 60 * MINUTE;
const NINE = { kind: "daily", time: "09:00" } as const;

/** This world's words in the learner's language. */
const say = (key: string) => clientI18n.t(`practice.automation.world.${key}` as MessageKey) as string;

/** The automation as registered: its card's lines with the picks the card held, and when it was made. */
type Made = { at: number; notify: AutomationNotify; until: AutomationUntil | null };
/** The one run: when the night began, and when the run started and ended (null until then). */
type Run = { nightAt: number; startedAt: number | null; endedAt: number | null };

/** What the world can change: the workspace, when the chapter opened, what the learner said, the answer, the automation and its run. */
export type AutomationModel = DeskModel & { openedAt: number; post: { text: string; at: number } | null; replied: boolean; made: Made | null; run: Run | null };

/** Whether the learner asked 개발 for something. */
export const posted = (model: AutomationModel) => model.post !== null;
/** Whether the bot's agent answered with the automation's card. */
export const replied = (model: AutomationModel) => model.replied;
/** Whether the card was registered. */
export const isMade = (model: AutomationModel) => model.made !== null;
/** Whether the run ended and the main conversation told what it found. */
export const told = (model: AutomationModel) => model.run?.endedAt != null;

function initial(): AutomationModel {
  const desk = oneTabDesk({ id: PANE, title: "Read the project", agent: agent({ pane_id: PANE, identity_label: "Read the project", agent_kind: "claude", group: "done", mark: "done", status_code: "done", elapsed: "3m" }) });
  return { ...desk, openedAt: Date.now(), post: null, replied: false, made: null, run: null };
}

/** When the answer came, and when the main conversation told the run. */
const repliedAt = (model: AutomationModel) => (model.post?.at ?? model.openedAt) + REPLIES_AFTER_MS;
const toldAt = (model: AutomationModel) => model.run?.endedAt ?? null;

/** How many times the conversation and its threads changed, which the window re-reads its pages by. */
const rev = (model: AutomationModel) => 1 + [model.post, model.replied, model.made, model.run?.startedAt, model.run?.endedAt].filter((one) => one != null && one !== false).length;

/** The next 09:00 on the learner's own clock after `nowMs`: tomorrow's once this morning's has gone. */
export function nextNine(nowMs: number): number {
  const at = new Date(nowMs);
  at.setHours(9, 0, 0, 0);
  if (at.getTime() <= nowMs) at.setDate(at.getDate() + 1);
  return at.getTime();
}

const method = (): AutomationMethod => ({ line: say("methodLine"), steps: [say("methodStep1"), say("methodStep2")], miss: say("methodMiss") });

/** The card the bot's answer holds: every line filled, so 등록 is one press. */
const draft = (): AutomationDraftCard => ({ name: say("name"), task: say("task"), bot: { id: DEV }, schedule: NINE, notify: "found", method: method() });

/** The bots, named in the learner's language when they are drawn. */
const bots = (model: AutomationModel): DeskBot[] => [
  deskBot("hide", "Hide", { default: true }),
  deskBot(DEV, say("dev"), { look: { animal: "cat", color: "teal" }, look_picked: true, project: { id: PLACE.project, name: PLACE.label, gone: false }, threads: thread(model) ? 1 : 0, running: running(model) ? 1 : 0 }),
];

const running = (model: AutomationModel) => model.run?.startedAt != null && model.run.endedAt === null;

/** 개발's lasting conversation as its row: thinking from the learner's words until the answer. */
function talk(model: AutomationModel): DeskThreadRow {
  const at = model.openedAt - DAY;
  const thinking = model.post !== null && !model.replied;
  const last = toldAt(model) ?? (model.replied ? repliedAt(model) : (model.post?.at ?? at + MINUTE));
  return {
    number: TALK, bot: DEV, source: "conversation", opener: { kind: "operator" }, at_unix_ms: at, last_at_unix_ms: last, last_reply_at_unix_ms: model.replied ? last : at + MINUTE, agent: "claude",
    title: say("dev"), text: say("earlierPost"), text_cut: false, files: 0, attachments: [], preview: null, summary: null, replies: 1 + (model.replied ? 1 : 0) + (told(model) ? 1 : 0), sessions: 0, state: thinking ? "thinking" : "done", wait: null,
    unread: false, mark: thinking ? "going" : "quiet", mark_read: false, blocked: null, rev: rev(model),
  };
}

/** The automation's one thread, from its run's start: at work while the run reads the issues, then done with what it found. */
function thread(model: AutomationModel): DeskThreadRow | null {
  const startedAt = model.run?.startedAt;
  if (startedAt == null) return null;
  const done = told(model);
  return {
    number: RUN_THREAD, bot: DEV, opener: { kind: "automation", id: AUTOMATION_ID, name: say("name"), day: "" }, origin: { conversation: TALK, item: ITEM.card, opened_by: "bot", asked_in: "conversation" },
    at_unix_ms: startedAt, last_at_unix_ms: model.run?.endedAt ?? startedAt, last_reply_at_unix_ms: model.run?.endedAt ?? startedAt, agent: "claude",
    title: say("name"), text: say("task"), text_cut: false, files: 0, attachments: [], preview: null, summary: done ? say("note") : null,
    replies: done ? 1 : 0, sessions: 0, state: done ? "done" : "working", wait: null, unread: false, mark: done ? "quiet" : "waiting", mark_read: false, blocked: null, rev: rev(model),
    projects: [{ id: PLACE.project, label: PLACE.label, gone: false }],
  };
}

const rows = (model: AutomationModel): DeskThreadRow[] => [thread(model)].filter((one): one is DeskThreadRow => one !== null);

/** 개발's 개요 part as the core composes it: its start folder, with the threads that went there. */
function parts(listed: readonly DeskThreadRow[]): DeskBotPart[] {
  const recent = [...listed].reverse().map((one) => ({ number: one.number, title: one.title, replies: one.replies, last_at_unix_ms: one.last_at_unix_ms }));
  return [{ project: { id: PLACE.project, label: PLACE.label, gone: false }, start: true, threads: listed.length, recent }];
}

/** The registered automation as the core's `automations` section lists it: its next run tomorrow at 09:00, its thread once a run made it. */
function automation(model: AutomationModel, nowMs: number): Automation | null {
  if (!model.made) return null;
  const { run } = model;
  const going = running(model) || (run !== null && run.startedAt === null);
  return {
    id: AUTOMATION_ID, name: say("name"), task: say("task"), schedule: NINE, reads_as: NINE, next_run_at_unix_ms: going ? null : nextNine(nowMs), agent: { kind: "claude" }, bot: { id: DEV },
    running: going, done: false, unseen: 0, records: [], origin: { thread: TALK, item: ITEM.card, draft: 0 }, notify: model.made.notify, ...(model.made.until ? { until: model.made.until } : {}), method: method(),
    ...(run?.startedAt != null ? { thread: { number: RUN_THREAD, bot: DEV, state: told(model) ? "done" : "working" } } : {}),
    ...(run?.endedAt != null ? { outcomes: { last: { at_unix_ms: run.endedAt, outcome: "found", note: say("note") }, found_at_unix_ms: run.endedAt } } : {}),
  };
}

function sections(model: AutomationModel): HideBotSections {
  const listed = rows(model);
  const desk: DeskSection = { selection: BOT_SELECTION, agents: [BOT_AGENT], settings: { enabled: true, location: "desk", threads_cap: 4 }, lane: { view_width: null, session_width: null }, bots: bots(model) };
  const working = listed.filter((one) => one.state === "working").map((one) => one.number);
  return {
    desk,
    threads: {
      rows: listed, more: false, live_rows: [], live_more: 0, sweep_rev: 0, counts: { asking: 0, reads: 0, active: working.length }, asking: [], active: working, unread: false, asks: [], unreadable: false,
      bots: bots(model).map((one) => ({ bot: one.id, rows_rev: rev(model), conversation: one.id === DEV ? talk(model) : null, unread: false, turn: false, counts: { asking: 0, reads: 0, active: one.id === DEV ? working.length : 0 }, more: false, parts: one.id === DEV ? parts(listed) : [] })),
    },
    jobs: { jobs: [], workers: [], named: [], records: [], moved: [], glance: { sessions: [], files: [] } },
    mentions: { sessions: [], projects: [{ id: PLACE.project, name: PLACE.label, sessions: [] }], threads: listed.map((one) => ({ number: one.number, bot: DEV, title: one.title, state: one.state })) },
  };
}

/** What the bot said at `at_ms`, with the automation card or the run it tells. */
const answer = (id: number, text: string, at_ms: number, part: Partial<Extract<DeskItem, { kind: "reply" }>> = {}): DeskItem => ({ kind: "reply", id, agent: "claude", text, at_ms, state: "done", thought_ms: null, mentions: [], missions: [], ...part });

const message = (item: number, text: string, at: number) => ({ item, text, mentions: [], attachments: [], at_unix_ms: at });

/** The conversation's page, or the run's thread's, as `read` answers it: the first message as the head, never among the items. */
function page(model: AutomationModel, number: number): DeskThreadPage | null {
  const { post, run } = model;
  if (number === TALK) {
    const row = talk(model);
    const at = toldAt(model);
    return {
      ...THREAD_PAGE, row, head: message(ITEM.earlier, say("earlierPost"), row.at_unix_ms), spawned: [], cards: [],
      items: [
        answer(ITEM.earlierReply, say("earlierReply"), row.at_unix_ms + MINUTE),
        ...(post ? [{ kind: "user" as const, id: ITEM.post, text: post.text, at_ms: post.at, mentions: [] }] : []),
        ...(model.replied ? [answer(ITEM.card, say("drafted"), repliedAt(model), { automation_drafts: [draft()] })] : []),
        ...(at !== null ? [answer(ITEM.told, say("told"), at, { automation_threads: [RUN_THREAD] })] : []),
      ],
    };
  }
  const row = number === RUN_THREAD ? thread(model) : null;
  if (!row || run?.startedAt == null) return null;
  const outcome = run.endedAt !== null ? { outcome: "found" as const, note: say("note") } : {};
  return {
    ...THREAD_PAGE, row, head: { ...message(1, "", run.startedAt), is_start: true },
    start: { ...message(ITEM.card, say("drafted"), repliedAt(model)), author: { kind: "bot", id: DEV, name: say("dev") }, agent: "claude" },
    items: [
      { kind: "user", id: RUN_ITEM.run, text: say("task"), at_ms: run.startedAt, mentions: [], attachments: [], author: { kind: "automation", id: AUTOMATION_ID, name: say("name"), day: "", run: { number: 1, ...outcome } } },
      ...(run.endedAt !== null ? [answer(RUN_ITEM.report, say("report"), run.endedAt)] : []),
    ],
    spawned: [], cards: [],
  };
}

const refused = (code: string): CallAnswer<unknown> => ({ ok: false, code });

/** Hide Bot's calls, answered as the core would: words to 개발, its conversation or the run's thread read; no bot is made here. */
function desk(model: AutomationModel, asked: DeskThreadCall): { model: AutomationModel | null; answer: CallAnswer<unknown> } {
  if ("send" in asked) {
    if (asked.send.thread !== undefined || asked.send.bot !== DEV || posted(model)) return { model: null, answer: refused("desk_thread_unavailable") };
    return { model: { ...model, post: { text: asked.send.text, at: Date.now() } }, answer: { ok: true, value: { thread: TALK } } };
  }
  if ("read" in asked) {
    const read = "thread" in asked.read ? page(model, asked.read.thread) : null;
    return { model: null, answer: read ? { ok: true, value: read } : refused("desk_thread_gone") };
  }
  if ("list" in asked) return { model: null, answer: { ok: true, value: { rows: [], more: false } } };
  return { model: null, answer: refused("desk_thread_unavailable") };
}

/** The night begins, unless a run is already under way or done. */
const night = (model: AutomationModel): AutomationModel | null => (model.made && !model.run ? { ...model, run: { nightAt: Date.now(), startedAt: null, endedAt: null } } : null);

/**
 * The automation's calls: only the card's register, as the core answers it (the card named, its 언제 filled), with its
 * first run at once for `등록하고 지금 한 번 해보기`; the practice has no form, so every other call is refused.
 */
function call(model: AutomationModel, asked: AutomationCall): { model: AutomationModel | null; answer: CallAnswer<unknown> } {
  if (asked.call !== "add" || !asked.card) return { model: null, answer: refused("automations_unavailable") };
  const { card } = asked;
  if (card.thread !== TALK || card.item !== ITEM.card || card.draft !== 0 || !model.replied) return { model: null, answer: refused("automation_card_unknown") };
  const made = { id: AUTOMATION_ID, name: say("name"), bot: DEV, next_run_at_unix_ms: nextNine(Date.now()) };
  if (model.made) return { model: null, answer: { ok: true, value: made } };
  const registered = { ...model, made: { at: Date.now(), notify: asked.notify ?? "found", until: asked.until ?? null } };
  return { model: asked.run_now ? night(registered) : registered, answer: { ok: true, value: made } };
}

function apply(model: AutomationModel, event: CoreEvent): AutomationModel | null {
  const { run } = model;
  switch (event.kind) {
    case REPLIES:
      return model.post && !model.replied ? { ...model, replied: true } : null;
    case NIGHT:
      return night(model);
    // `지금 한 번 해보기` on the registered card, before a run went.
    case "automation_run":
      return event.payload.id === AUTOMATION_ID ? night(model) : null;
    case RUN_STARTS:
      return run && run.startedAt === null ? { ...model, run: { ...run, startedAt: Date.now() } } : null;
    case RUN_ENDS:
      return run?.startedAt != null && run.endedAt === null ? { ...model, run: { ...run, endedAt: Date.now() } } : null;
  }
  const changed = applyDesk(model, event);
  return changed ? { ...model, ...changed } : null;
}

/** The world's own beats: the answer a moment after the words, the run after the night, its report after it read the issues. */
function later(model: AutomationModel): { at: number; event: CoreEvent } | null {
  const { run } = model;
  if (model.post && !model.replied) return { at: model.post.at + REPLIES_AFTER_MS, event: { kind: REPLIES, payload: {} } };
  if (run && run.startedAt === null) return { at: run.nightAt + NIGHT_MS, event: { kind: RUN_STARTS, payload: {} } };
  if (run?.startedAt != null && run.endedAt === null) return { at: run.startedAt + RUN_MS, event: { kind: RUN_ENDS, payload: {} } };
  return null;
}

/** This machine's usage read, for 개요's week line alone. */
const usage = (nowMs: number): NodeUsage => ({ node: "practice", agents: [], history: null, bots: [botWeek(DEV, nowMs)] });

function snapshot(model: AutomationModel, nowMs: number): WorldSnapshot {
  // 개발 thinking in its conversation, or the run's thread at work, stands on the core's notice list: its tile's working dot.
  const working = [talk(model), ...rows(model)].filter((one) => one.state === "thinking" || one.state === "working").map((one) => noticeItem("bot_thread_working", { kind: "bot", device: "local", bot: DEV, thread: one.number }, "working"));
  const made = automation(model, nowMs);
  return { ...deskSnapshot([{ place: PLACE, model }], PLACE.project, nowMs), usage: usage(nowMs), hideBot: sections(model), automations: { items: made ? [made] : [], unseen: 0 }, notices: working };
}

export const AUTOMATION_WORLD: PracticeWorld<AutomationModel> = {
  initial,
  apply,
  snapshot,
  panes: (model) => model.panes.map((pane) => pane.id),
  screen: () => `${shellScreen(PLACE)}\r\n> Read the project.\r\nI read the project.\r\n`,
  desk,
  call,
  later,
  room: DEV,
};
