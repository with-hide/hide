// The Hide Bot chapter's world (PRD Hide Bot 2): one invented project with an
// agent at rest, and Hide Bot on with three bots, Hide, 투자 and 마케팅, the
// chapter opening in 투자's room (`room`), its start folder that project
// and its last seven days counted, so 개요 asks for nothing. The room holds
// one answered post from yesterday, so it opens as a room at work and not
// as the empty room's examples. A post the learner sends there is a thread
// of 투자 (`send`), which its agent
// thinks about and, a few seconds later, answers, starting a session for it
// whose report file is opened; the room's 개요 then lists that session and
// file. The automation's post is the What's new card's to show, not this
// chapter's. Its words are in the learner's
// language (`practice.hide-bots.world.*`), since the chapter is the one the
// What's new window's Hide Bot card opens and tells that card's story. No
// agent runs and nothing leaves the page: the threads, the session and the
// file are invented, and no price or stock is named.

import type { DeskThreadCall } from "../../deskThreadCall";
import type { BotWeek, NodeUsage } from "../../generated/hided-ws";
import type { MessageKey } from "../../i18n/catalogs";
import { clientI18n } from "../../i18n/translator";
import { noticeItem } from "../../noticeStandIn";
import type { DeskAgent, DeskBot, DeskBotPart, DeskGlanceFile, DeskItem, DeskJob, DeskSection, DeskThreadPage, DeskThreadRow } from "../../snapshot";
import type { CallAnswer } from "../../windowCall";
import type { CoreEvent, HideBotSections, PracticeWorld, WorldSnapshot } from "../world";
import { agent, applyDesk, deskSnapshot, oneTabDesk, projectPath, shellScreen, type DeskModel, type PracticePlace } from "./kit";

const PLACE: PracticePlace = { project: "invest-notes", label: "invest-notes", branch: "main" };
const PANE = "hide-bots-agent";
/** The bot whose room the chapter opens in, and the session its answer starts. */
export const INVEST = "invest";
export const SESSION_PANE = "hide-bots-session";
/** Yesterday's post, then the learner's. */
const EARLIER = 1;
const POST = 2;
/** How long after the post the bot's agent answers. */
const REPLIES_AFTER_MS = 2_500;
/** Told to the world when the bot's agent answers the post. */
export const REPLIES = "practice_hide_bot_replies";
const MINUTE = 60_000;
const DAY = 24 * 60 * MINUTE;

const SELECTION = { agent: "claude" as const, model: null, effort: null };
const CLAUDE: DeskAgent = { id: "claude", label: "Claude Code", state: "ready", detail: null, signed_in: true, login_command: "claude", models: [], efforts: [] };

/** This world's words in the learner's language. */
const say = (key: string) => clientI18n.t(`practice.hide-bots.world.${key}` as MessageKey) as string;

/** What the world can change: the workspace, when the chapter opened, the thread the learner posted and when, and whether its agent has answered. */
export type HideBotsModel = DeskModel & { openedAt: number; post: { text: string; at: number } | null; replied: boolean };

/** Whether the learner posted in 투자's room. */
export const posted = (model: HideBotsModel) => model.post !== null;
/** Whether the bot's agent answered the post. */
export const replied = (model: HideBotsModel) => model.replied;

function bot(id: string, name: string, part: Partial<DeskBot> = {}): DeskBot {
  return { id, name, default: false, look: null, look_picked: false, photo: null, agent: "claude", model: null, effort: null, selection: SELECTION, project: null, words: "", memory: true, memory_problem: null, threads: 0, running: 0, ...part };
}

/** The bots, named in the learner's language when they are drawn. */
const bots = (): DeskBot[] => [
  bot("hide", "Hide", { default: true }),
  bot(INVEST, say("invest"), { look: { animal: "fox", color: "mustard" }, look_picked: true, project: { id: PLACE.project, name: PLACE.label, gone: false } }),
  bot("marketing", say("marketing"), { look: { animal: "otter", color: "coral" }, look_picked: true }),
];

function initial(): HideBotsModel {
  const desk = oneTabDesk({ id: PANE, title: "Read the project", agent: agent({ pane_id: PANE, identity_label: "Read the project", agent_kind: "claude", group: "done", mark: "done", status_code: "done", elapsed: "3m" }) });
  return { ...desk, openedAt: Date.now(), post: null, replied: false };
}

/** 투자's last seven days as the core counts them, so 개요's line reads as it does for a bot at work. */
function week(nowMs: number): BotWeek {
  const days = [0.2, 0, 0.3, 0.1, 0, 0.2, 0.4].map((share, at) => ({ date: new Date(nowMs - (6 - at) * DAY).toISOString().slice(0, 10), micro_usd: Math.round(share * 1_000_000) }));
  return {
    bot: INVEST, micro_usd: 1_200_000, tokens: 260_000, days, models: [], models_more: 0, projects: [], projects_more: 0, costly: [],
    threads: 4, replies: 5, sessions: 3, worked_ms: 25 * MINUTE, missions: 0, missions_ended: 0, unpriced_agents: [], partial: false, waiting: false, stale: false, limited: false,
  };
}

/** This machine's usage read, for 개요's week line alone. */
const usage = (nowMs: number): NodeUsage => ({ node: "practice", agents: [], history: null, bots: [week(nowMs)] });

/** The learner's post as its thread's row: thought about, then answered with a session started. */
function row(model: HideBotsModel): DeskThreadRow | null {
  if (!model.post) return null;
  const answered = model.replied;
  const replyAt = answered ? model.post.at + REPLIES_AFTER_MS : undefined;
  return {
    number: POST, bot: INVEST, opener: { kind: "operator" }, at_unix_ms: model.post.at, last_at_unix_ms: replyAt ?? model.post.at, last_reply_at_unix_ms: replyAt, agent: "claude",
    title: model.post.text, text: model.post.text, text_cut: false, files: 0, attachments: [], preview: answered ? { kind: "text", text: say("reply") } : null, summary: null,
    replies: answered ? 1 : 0, sessions: answered ? 1 : 0, state: answered ? "done" : "thinking", wait: null, unread: false, mark: answered ? "done" : "going", mark_read: false, blocked: null, rev: answered ? 2 : 1,
    // The core records the project the thread's session went to (operator decision 2026-12-04).
    projects: answered ? [{ id: PLACE.project, label: PLACE.label, gone: false }] : [],
  };
}

/** Yesterday's post at this hour, answered in the start folder without a session. */
function earlier(model: HideBotsModel): DeskThreadRow {
  const at = model.openedAt - DAY;
  const text = say("earlierPost");
  return {
    number: EARLIER, bot: INVEST, opener: { kind: "operator" }, at_unix_ms: at, last_at_unix_ms: at + MINUTE, last_reply_at_unix_ms: at + MINUTE, agent: "claude",
    title: text, text, text_cut: false, files: 0, attachments: [], preview: { kind: "text", text: say("earlierReply") }, summary: null,
    replies: 1, sessions: 0, state: "done", wait: null, unread: false, mark: "done", mark_read: true, blocked: null, rev: 1, projects: [{ id: PLACE.project, label: PLACE.label, gone: false }],
  };
}

/** The room's rows, oldest first: yesterday's post, then the learner's once sent. */
const rows = (model: HideBotsModel): DeskThreadRow[] => [earlier(model), row(model)].filter((one): one is DeskThreadRow => one !== null);

/** 투자's 개요 part as the core composes it: its start folder, with the threads that went there. */
function parts(listed: readonly DeskThreadRow[]): DeskBotPart[] {
  const recent = [...listed].reverse().map((one) => ({ number: one.number, title: one.title, replies: one.replies, last_at_unix_ms: one.last_at_unix_ms }));
  return [{ project: { id: PLACE.project, label: PLACE.label, gone: false }, start: true, threads: listed.filter((one) => (one.projects ?? []).length > 0).length, recent }];
}

/** The session the answer started, as the core's card of it, once the agent answered. */
function session(model: HideBotsModel): DeskJob | null {
  if (!model.replied || !model.post) return null;
  return {
    id: `pane:${SESSION_PANE}`, agent_id: null, pane_id: SESSION_PANE, title: say("session"), agent_kind: "claude", project: { workspace_id: PLACE.project, label: PLACE.label }, location: { kind: "checkout", label: PLACE.branch },
    state: "open", activity: "working", queue_position: null, now: say("sessionNow"), plan: null, question: null, summary: null, pull_requests: [], outputs: [file(model)], joined: false,
    reason: null, failure: null, ask: null, mark: "going", mark_read: false, machine: null, disconnected: false, changed_at_unix_ms: model.post.at + REPLIES_AFTER_MS, read: true, mission: null, workers: [], thread: POST, bot: INVEST,
  };
}

function file(model: HideBotsModel): DeskGlanceFile {
  const label = say("report");
  return { id: "watchlist-notes", kind: "doc", label, thumb: null, seen: false, pr_state: null, device_id: "local", checkout: projectPath(PLACE), path: `${projectPath(PLACE)}/${label}`, url: null, pane_id: SESSION_PANE, thread: POST, bot: INVEST, opened_at_unix_ms: (model.post?.at ?? 0) + REPLIES_AFTER_MS };
}

function sections(model: HideBotsModel): HideBotSections {
  const listed = rows(model);
  const card = session(model);
  const desk: DeskSection = {
    selection: SELECTION, agents: [CLAUDE],
    settings: { enabled: true, location: "desk", threads_cap: 4, permission: "agent" },
    lane: { view_width: null, session_width: null },
    bots: bots().map((one) => (one.id === INVEST ? { ...one, threads: listed.length, running: card ? 1 : 0 } : one)),
  };
  const thinking = listed.filter((one) => one.state === "thinking").map((one) => one.number);
  return {
    desk,
    threads: {
      rows: listed, more: false, live_rows: [], live_more: 0, sweep_rev: 0, counts: { asking: 0, reads: 0, active: thinking.length }, asking: [], active: thinking, unread: false, asks: [], unreadable: false,
      bots: bots().map((one) => ({ bot: one.id, unread: false, turn: false, counts: { asking: 0, reads: 0, active: one.id === INVEST ? thinking.length : 0 }, more: false, parts: one.id === INVEST ? parts(listed) : [] })),
    },
    jobs: { jobs: card ? [card] : [], workers: [], named: [], records: [], moved: [], glance: { sessions: card ? [SESSION_PANE] : [], files: card ? [file(model)] : [] } },
    mentions: { sessions: [], projects: [{ id: PLACE.project, name: PLACE.label, sessions: [] }], threads: listed.map((one) => ({ number: one.number, bot: INVEST, title: one.title, state: one.state })) },
  };
}

/** A thread's page, as `read` answers it: the post as its head, then the answer and, for the learner's, the session it started. */
function page(model: HideBotsModel, thread: number): DeskThreadPage | null {
  const listed = rows(model).find((one) => one.number === thread);
  if (!listed) return null;
  const card = thread === POST ? session(model) : null;
  const answered = listed.state === "done";
  const replyAt = listed.last_reply_at_unix_ms ?? listed.at_unix_ms;
  // The head is never among the items.
  const items: DeskItem[] = [];
  if (answered) {
    items.push({
      kind: "reply", id: 2, agent: "claude", text: thread === POST ? say("reply") : say("earlierReply"), at_ms: replyAt, state: "done", thought_ms: 1_800,
      mentions: card ? [{ pane_id: SESSION_PANE, name: card.title, agent_kind: "claude", mark: "going" }] : [], missions: [],
    });
  }
  return {
    row: listed, agent: "claude", model: null, effort: null, head: { item: 1, text: listed.text, mentions: [], attachments: [], at_unix_ms: listed.at_unix_ms }, items, more: false,
    queued: [], queued_max: 8, queued_paused: false, queued_held: false, queued_cleared: null,
    spawned: card ? [{ job_id: card.id, pane_id: SESSION_PANE, card }] : [], cards: card ? [card] : [], records: [], gone_threads: [],
  };
}

const refused = (code: string): CallAnswer<unknown> => ({ ok: false, code });

/** Hide Bot's calls, answered as the core would: a post in 투자's room, a thread read or listed; no bot is made here. */
function call(model: HideBotsModel, asked: DeskThreadCall): { model: HideBotsModel | null; answer: CallAnswer<unknown> } {
  if ("send" in asked) {
    if (asked.send.thread !== undefined || asked.send.bot !== INVEST || posted(model)) return { model: null, answer: refused("desk_thread_unavailable") };
    return { model: { ...model, post: { text: asked.send.text, at: Date.now() } }, answer: { ok: true, value: { thread: POST } } };
  }
  if ("read" in asked) {
    const read = "thread" in asked.read ? page(model, asked.read.thread) : null;
    return { model: null, answer: read ? { ok: true, value: read } : refused("desk_thread_gone") };
  }
  if ("list" in asked) return { model: null, answer: { ok: true, value: { rows: [], more: false } } };
  return { model: null, answer: refused("desk_thread_unavailable") };
}

function apply(model: HideBotsModel, event: CoreEvent): HideBotsModel | null {
  if (event.kind === REPLIES) return model.post && !model.replied ? { ...model, replied: true } : null;
  const desk = applyDesk(model, event);
  return desk ? { ...model, ...desk } : null;
}

function snapshot(model: HideBotsModel, nowMs: number): WorldSnapshot {
  // A thread of 투자's that thinks, or whose session works, stands at work on the core's notice list: its tile's working dot.
  const working = rows(model).filter((one) => one.state === "thinking" || one.state === "working").map((one) => noticeItem("bot_thread_working", { kind: "bot", device: "local", bot: INVEST, thread: one.number }, "working"));
  return { ...deskSnapshot([{ place: PLACE, model }], PLACE.project, nowMs), usage: usage(nowMs), hideBot: sections(model), notices: working };
}

export const HIDE_BOTS_WORLD: PracticeWorld<HideBotsModel> = {
  initial,
  apply,
  snapshot,
  panes: (model) => model.panes.map((pane) => pane.id),
  screen: () => `${shellScreen(PLACE)}\r\n> Read the project.\r\nI read the project.\r\n`,
  desk: call,
  // The bot's agent answers the post a few seconds after it went, as an agent at work would.
  later: (model) => (model.post && !model.replied ? { at: model.post.at + REPLIES_AFTER_MS, event: { kind: REPLIES, payload: {} } } : null),
  // The report the answer made up, where 개요 lists it.
  examples: ["[data-desk-glance-file]"],
  room: INVEST,
};
