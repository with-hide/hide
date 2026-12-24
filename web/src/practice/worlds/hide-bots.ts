// The bot chapters' world (PRD Hide Bot 2, mission-163): one invented notes
// folder with an agent at rest, and Hide Bot on with three bots, Hide, 공부 and
// 집안일, the chapter opening in Hide's room (`room`), the default bot's, its
// start folder that folder and its last seven days counted, so 개요 asks for
// nothing. Hide's one lasting conversation holds yesterday's everyday request (a
// trip to plan), its answer on Claude Code and the thread that answer opened,
// done, with the plan it wrote; so the room opens at work, with one thread line
// to glance at. Claude Code and Codex are
// both ready: a pick of Codex in the box's agent bar (`desk_select`) waits for
// the next message, which the core hands to a Codex session with the
// conversation so far; a few seconds later the conversation says `여기부터 Codex`
// and Codex answers from what was said with Claude the day before. Its words
// are in the learner's language (`practice.hide-bots.world.*`), since the
// first run's bot way opens this chapter. No agent runs and nothing leaves
// the page: the thread and the file are invented, and no place, price or business is named.

import type { DeskThreadCall } from "../../deskThreadCall";
import type { NodeUsage } from "../../generated/hided-ws";
import type { MessageKey } from "../../i18n/catalogs";
import { clientI18n } from "../../i18n/translator";
import { noticeItem } from "../../noticeStandIn";
import type { DeskAgent, DeskAgentId, DeskBot, DeskBotPart, DeskGlanceFile, DeskItem, DeskSection, DeskThreadPage, DeskThreadRow } from "../../snapshot";
import type { CallAnswer } from "../../windowCall";
import type { CoreEvent, HideBotSections, PracticeWorld, WorldSnapshot } from "../world";
import { agent, applyDesk, BOT_AGENT, BOT_SELECTION, botWeek, deskBot, deskSnapshot, oneTabDesk, projectPath, shellScreen, THREAD_PAGE, type DeskModel, type PracticePlace } from "./kit";

const PLACE: PracticePlace = { project: "notes", label: "notes", branch: "main" };
const PANE = "hide-bots-agent";
/** The bot whose room the chapter opens in: Hide, the default one. */
export const ROOM = "hide";
/** Hide's lasting conversation, and the thread yesterday's answer opened. */
export const TALK = 4_503_599_627_370_497;
const DONE = 1;
/** The conversation's items: yesterday's request and answer, then the learner's words, the agent's line and the answer. */
const ITEM = { earlier: 1, earlierReply: 2, post: 3, from: 4, reply: 5 } as const;
/** The agent the learner switches to. */
export const SWITCH_TO: DeskAgentId = "codex";
const CODEX: DeskAgent = { ...BOT_AGENT, id: SWITCH_TO, label: "Codex", login_command: "codex" };
/** How long after the learner's words the conversation's agent answers. */
const REPLIES_AFTER_MS = 2_500;
/** Told to the world when the conversation's agent answers. */
export const REPLIES = "practice_hide_bot_replies";
const MINUTE = 60_000;
const DAY = 24 * 60 * MINUTE;

/** This world's words in the learner's language. */
const say = (key: string) => clientI18n.t(`practice.hide-bots.world.${key}` as MessageKey) as string;

/**
 * What the world can change: the workspace, when the chapter opened, the agent picked for the next message, what the
 * learner said, when and to which agent, whether that agent has answered, and the conversation's `rev`, which moves
 * with each of them so the window reads its page again.
 */
export type HideBotsModel = DeskModel & { openedAt: number; next: DeskAgentId | null; post: { text: string; at: number; agent: DeskAgentId } | null; replied: boolean; rev: number };

/** Whether another agent waits for the conversation's next message. */
export const switched = (model: HideBotsModel) => model.next === SWITCH_TO || model.post?.agent === SWITCH_TO;
/** Whether the learner said something to Hide. */
export const posted = (model: HideBotsModel) => model.post !== null;
/** Whether the conversation's agent answered. */
export const replied = (model: HideBotsModel) => model.replied;

/** The agent the conversation runs on now: the one the learner's words opened once it answered, else Claude Code. */
const runsOn = (model: HideBotsModel): DeskAgentId => (model.post && model.replied ? model.post.agent : BOT_SELECTION.agent);

/** The bots, named in the learner's language when they are drawn. */
const bots = (): DeskBot[] => [
  deskBot(ROOM, "Hide", { default: true, project: { id: PLACE.project, name: PLACE.label, gone: false } }),
  deskBot("study", say("study"), { look: { animal: "fox", color: "mustard" }, look_picked: true }),
  deskBot("home", say("home"), { look: { animal: "otter", color: "coral" }, look_picked: true }),
];

function initial(): HideBotsModel {
  const desk = oneTabDesk({ id: PANE, title: "Read the project", agent: agent({ pane_id: PANE, identity_label: "Read the project", agent_kind: "claude", group: "done", mark: "done", status_code: "done", elapsed: "3m" }) });
  return { ...desk, openedAt: Date.now(), next: null, post: null, replied: false, rev: 1 };
}

/** This machine's usage read, for 개요's week line alone. */
const usage = (nowMs: number): NodeUsage => ({ node: "practice", agents: [], history: null, bots: [botWeek(ROOM, nowMs)] });

/** Hide's lasting conversation as its row: thinking from the learner's words until the answer. */
function talk(model: HideBotsModel): DeskThreadRow {
  const at = model.openedAt - DAY;
  const last = model.post ? model.post.at + (model.replied ? REPLIES_AFTER_MS : 0) : at + MINUTE;
  const thinking = model.post !== null && !model.replied;
  return {
    number: TALK, bot: ROOM, source: "conversation", opener: { kind: "operator" }, at_unix_ms: at, last_at_unix_ms: last, last_reply_at_unix_ms: model.replied ? last : at + MINUTE, agent: runsOn(model),
    title: "Hide", text: say("earlierPost"), text_cut: false, files: 0, attachments: [], preview: null, summary: null, replies: model.replied ? 2 : 1, sessions: 0, state: thinking ? "thinking" : "done", wait: null,
    unread: false, mark: thinking ? "going" : "quiet", mark_read: false, blocked: null, rev: model.rev, projects: [], running: 0, waiting_since_unix_ms: null, moved_at_unix_ms: last,
  };
}

/** The thread yesterday's answer opened, done, its file made. */
function done(model: HideBotsModel): DeskThreadRow {
  const at = model.openedAt - DAY + MINUTE;
  return {
    number: DONE, bot: ROOM, opener: { kind: "operator" }, origin: { conversation: TALK, item: ITEM.earlierReply, opened_by: "bot", asked_in: "conversation" }, at_unix_ms: at, last_at_unix_ms: at + 4 * MINUTE, last_reply_at_unix_ms: at + 4 * MINUTE, agent: "claude",
    title: say("thread"), text: say("told"), text_cut: false, files: 1, attachments: [], preview: { kind: "text", text: say("threadReply") }, summary: null,
    replies: 1, sessions: 0, state: "done", wait: null, unread: false, mark: "quiet", mark_read: false, blocked: null, rev: 1,
    projects: [{ id: PLACE.project, label: PLACE.label, gone: false }], running: 0, waiting_since_unix_ms: null, moved_at_unix_ms: at + 4 * MINUTE,
  };
}

/** Hide's 개요 part as the core composes it: its start folder, with the thread that went there. */
function parts(model: HideBotsModel): DeskBotPart[] {
  const row = done(model);
  return [{ project: { id: PLACE.project, label: PLACE.label, gone: false }, start: true, threads: 1, recent: [{ number: row.number, title: row.title, replies: row.replies, last_at_unix_ms: row.last_at_unix_ms }] }];
}

function file(model: HideBotsModel): DeskGlanceFile {
  const label = say("report");
  return { id: "trip-plan", kind: "doc", label, thumb: null, seen: true, pr_state: null, device_id: "local", checkout: projectPath(PLACE), path: `${projectPath(PLACE)}/${label}`, url: null, pane_id: null, thread: DONE, bot: ROOM, opened_at_unix_ms: model.openedAt - DAY + 5 * MINUTE };
}

function sections(model: HideBotsModel): HideBotSections {
  const listed = [done(model)];
  const desk: DeskSection = {
    selection: BOT_SELECTION, agents: [BOT_AGENT, CODEX],
    settings: { enabled: true, location: "desk", threads_cap: 4 },
    lane: { view_width: null, session_width: null },
    bots: bots().map((one) => (one.id === ROOM ? { ...one, threads: listed.length } : one)), spoken_posts: false, bot_talk: false,
  };
  return {
    desk,
    threads: {
      rows: listed, more: false, live_rows: [], live_more: 0, sweep_rev: 0, counts: { asking: 0, reads: 0, active: 0 }, asking: [], active: [], unread: false, asks: [], unreadable: false,
      bots: bots().map((one) => ({ bot: one.id, desk: TALK, listed: one.id === ROOM ? listed.length : 0, opened: { room: one.id === ROOM ? listed.length : 0, automation: 0, outside: 0 }, outside: [], outside_unread: false, rows_rev: model.rev, conversation: one.id === ROOM ? talk(model) : null, unread: false, turn: false, counts: { asking: 0, reads: 0, active: 0 }, more: false, parts: one.id === ROOM ? parts(model) : [] })), sources: [], resting: [], reads: [],
    },
    jobs: { jobs: [], workers: [], named: [], records: [], moved: [], glance: { sessions: [], files: [file(model)], bot_files_more: {} } },
    mentions: { sessions: [], projects: [{ id: PLACE.project, name: PLACE.label, sessions: [] }], threads: listed.map((one) => ({ number: one.number, bot: ROOM, title: one.title, text: one.text, state: one.state })) },
  };
}

/** What the conversation's agent `by` said at `at_ms`. */
const answer = (id: number, by: DeskAgentId, text: string, at_ms: number): DeskItem => ({ kind: "reply", id, agent: by, text, at_ms, state: "done", thought_ms: null, mentions: [], missions: [], steps: {} });

/** The conversation's page, or the thread's, as `read` answers it: the first message as the head, never among the items. */
function page(model: HideBotsModel, thread: number): DeskThreadPage | null {
  const message = (item: number, text: string, at: number) => ({ item, text, author: { kind: "operator" as const }, mentions: [], attachments: [], at_unix_ms: at });
  if (thread === TALK) {
    const row = talk(model);
    const { post } = model;
    const handed = post !== null && model.replied && post.agent !== BOT_SELECTION.agent;
    // Another agent picked waits for the next message until its session opened (`DeskThreadPage.switch`).
    const waiting = post && !model.replied ? post.agent : model.next;
    return {
      ...THREAD_PAGE, agent: runsOn(model), row, head: message(ITEM.earlier, say("earlierPost"), row.at_unix_ms), spawned: [], cards: [],
      ...(waiting && waiting !== runsOn(model) ? { switch: { agent: waiting, model: null, effort: null } } : {}),
      items: [
        answer(ITEM.earlierReply, BOT_SELECTION.agent, say("earlierReply"), row.at_unix_ms + MINUTE),
        ...(post ? [{ kind: "user" as const, id: ITEM.post, text: post.text, at_ms: post.at, mentions: [] }] : []),
        // Once the new agent's session opened the conversation says so, then its answer (mission-163).
        ...(handed ? [{ kind: "profile" as const, id: ITEM.from, name: null, agent: post.agent }] : []),
        ...(post && model.replied ? [answer(ITEM.reply, post.agent, say("answer"), post.at + REPLIES_AFTER_MS)] : []),
      ],
    };
  }
  if (thread !== DONE) return null;
  const row = done(model);
  const author = { kind: "bot" as const, id: ROOM, name: "Hide" };
  return {
    ...THREAD_PAGE, row, head: { ...message(1, say("told"), row.at_unix_ms), author }, start: { ...message(ITEM.earlierReply, say("earlierReply"), row.at_unix_ms), author, agent: "claude" },
    items: [answer(2, "claude", say("threadReply"), row.last_at_unix_ms)], spawned: [], cards: [],
  };
}

const refused = (code: string): CallAnswer<unknown> => ({ ok: false, code });

/** Hide Bot's calls, answered as the core would: words to Hide, its conversation or thread read; no bot is made here. */
function call(model: HideBotsModel, asked: DeskThreadCall): { model: HideBotsModel | null; answer: CallAnswer<unknown> } {
  if ("send" in asked) {
    if (asked.send.thread !== undefined || asked.send.bot !== ROOM || posted(model)) return { model: null, answer: refused("desk_thread_unavailable") };
    return { model: { ...model, next: null, post: { text: asked.send.text, at: Date.now(), agent: model.next ?? runsOn(model) }, rev: model.rev + 1 }, answer: { ok: true, value: { thread: TALK } } };
  }
  if ("read" in asked) {
    const read = "thread" in asked.read ? page(model, asked.read.thread) : null;
    return { model: null, answer: read ? { ok: true, value: read } : refused("desk_thread_gone") };
  }
  if ("list" in asked) return { model: null, answer: { ok: true, value: { rows: [], more: false } } };
  return { model: null, answer: refused("desk_thread_unavailable") };
}

/** `desk_select` on the conversation: another agent waits for the next message, and its own agent again drops the wait. */
function select(model: HideBotsModel, payload: Record<string, unknown>): HideBotsModel | null {
  if (payload.thread !== TALK || typeof payload.agent !== "string") return null;
  const next = payload.agent === runsOn(model) ? null : payload.agent;
  return next === model.next ? null : { ...model, next, rev: model.rev + 1 };
}

function apply(model: HideBotsModel, event: CoreEvent): HideBotsModel | null {
  if (event.kind === REPLIES) return model.post && !model.replied ? { ...model, replied: true, rev: model.rev + 1 } : null;
  if (event.kind === "desk_select") return select(model, event.payload as Record<string, unknown>);
  const desk = applyDesk(model, event);
  return desk ? { ...model, ...desk } : null;
}

function snapshot(model: HideBotsModel, nowMs: number): WorldSnapshot {
  // Hide thinking in its conversation stands on the core's notice list: its tile's working dot.
  const working = talk(model).state === "thinking" ? [noticeItem("bot_thread_working", { kind: "bot", device: "local", bot: ROOM, thread: TALK }, "working")] : [];
  return { ...deskSnapshot([{ place: PLACE, model }], PLACE.project, nowMs), usage: usage(nowMs), hideBot: sections(model), notices: working };
}

export const HIDE_BOTS_WORLD: PracticeWorld<HideBotsModel> = {
  initial,
  apply,
  snapshot,
  panes: (model) => model.panes.map((pane) => pane.id),
  screen: () => `${shellScreen(PLACE)}\r\n> Read the project.\r\nI read the project.\r\n`,
  desk: call,
  // The bot's agent answers a few seconds after the words went, as an agent at work would.
  later: (model) => (model.post && !model.replied ? { at: model.post.at + REPLIES_AFTER_MS, event: { kind: REPLIES, payload: {} } } : null),
  room: ROOM,
};
