// The Hide Bots chapter's world (PRD Hide Bot 2): one invented project with an
// agent at rest, and Hide Bot on with Hide as its only bot. The learner makes a
// second bot from the sidebar's bot section, and the world answers as the core
// does (`desk_thread_call` `bot_create`): the bot's tile comes in and its room
// opens. A post in the room is a thread of that bot (`send`), which its agent
// thinks about and, a few seconds later, answers, starting a session for it
// whose file is opened; the room's 개요 then lists that session and file. No
// agent runs and nothing leaves the page: the thread's words, the session and
// the file are invented.

import type { DeskThreadCall } from "../../deskThreadCall";
import type { DeskAgent, DeskBot, DeskBotPart, DeskGlanceFile, DeskItem, DeskJob, DeskSection, DeskThreadPage, DeskThreadRow } from "../../snapshot";
import type { CallAnswer } from "../../windowCall";
import type { CoreEvent, HideBotSections, PracticeWorld, WorldSnapshot } from "../world";
import { agent, applyDesk, deskSnapshot, oneTabDesk, shellScreen, type DeskModel, type PracticePlace } from "./kit";

const PLACE: PracticePlace = { project: "hide-practice", label: "hide-practice", branch: "main" };
const PANE = "hide-bots-agent";
/** The bot the learner makes, by the id the core would give it, and the session its thread starts. */
export const MADE_BOT = "practice-bot";
export const SESSION_PANE = "hide-bots-session";
/** How long after the post the bot's agent answers. */
const REPLIES_AFTER_MS = 2_500;
/** Told to the world when the bot's agent answers the post. */
export const REPLIES = "practice_hide_bot_replies";

const SELECTION = { agent: "claude" as const, model: null, effort: null };
const CLAUDE: DeskAgent = { id: "claude", label: "Claude Code", state: "ready", detail: null, signed_in: true, login_command: "claude", models: [], efforts: [] };
const HIDE: DeskBot = bot("hide", "Hide", { default: true });
const REPLY = "Two checks are left: the signed build and the Windows install. I started a session for the install and wrote what it checks in install-check.md.";

/**
 * What the world can change: the workspace, the bots (Hide, then the one the learner made), the thread the learner
 * posted and when, and whether its agent has answered.
 */
export type HideBotsModel = DeskModel & { bots: DeskBot[]; post: { text: string; at: number } | null; replied: boolean };

/** Whether the learner made a bot. */
export const made = (model: HideBotsModel) => model.bots.length > 1;
/** Whether the learner posted in the made bot's room. */
export const posted = (model: HideBotsModel) => model.post !== null;
/** Whether the bot's agent answered the post. */
export const replied = (model: HideBotsModel) => model.replied;

function bot(id: string, name: string, part: Partial<DeskBot> = {}): DeskBot {
  return { id, name, default: false, look: null, look_picked: false, photo: null, agent: "claude", model: null, effort: null, selection: SELECTION, project: null, words: "", memory: true, memory_problem: null, threads: 0, running: 0, ...part };
}

function initial(): HideBotsModel {
  const desk = oneTabDesk({ id: PANE, title: "Read the project", agent: agent({ pane_id: PANE, identity_label: "Read the project", agent_kind: "claude", group: "done", mark: "done", status_code: "done", elapsed: "3m" }) });
  return { ...desk, bots: [HIDE], post: null, replied: false };
}

/** The learner's post as its thread's row: thought about, then answered with a session started. */
function row(model: HideBotsModel): DeskThreadRow | null {
  if (!model.post) return null;
  const answered = model.replied;
  const replyAt = answered ? model.post.at + REPLIES_AFTER_MS : undefined;
  return {
    number: 1, bot: MADE_BOT, opener: { kind: "operator" }, at_unix_ms: model.post.at, last_at_unix_ms: replyAt ?? model.post.at, last_reply_at_unix_ms: replyAt, agent: "claude",
    title: model.post.text, text: model.post.text, text_cut: false, files: 0, attachments: [], preview: answered ? { kind: "text", text: REPLY } : null, summary: null,
    replies: answered ? 1 : 0, sessions: answered ? 1 : 0, state: answered ? "done" : "thinking", wait: null, unread: false, mark: answered ? "done" : "going", mark_read: false, blocked: null, rev: answered ? 2 : 1,
    // The core records the project the thread's session went to (operator decision 2026-12-04).
    projects: answered ? [{ id: PLACE.project, label: PLACE.label, gone: false }] : [],
  };
}

/** The made bot's 개요 parts as the core composes them from its one thread: where it went, else 프로젝트 없음. */
function parts(listed: DeskThreadRow | null): DeskBotPart[] {
  if (!listed) return [];
  const recent = [{ number: listed.number, title: listed.title, replies: listed.replies, last_at_unix_ms: listed.last_at_unix_ms }];
  const went = listed.projects ?? [];
  return went.length === 0 ? [{ project: null, start: false, threads: 1, recent }] : went.map((project) => ({ project, start: false, threads: 1, recent }));
}

/** The session the answer started, as the core's card of it, once the agent answered. */
function session(model: HideBotsModel): DeskJob | null {
  if (!model.replied || !model.post) return null;
  return {
    id: `pane:${SESSION_PANE}`, agent_id: null, pane_id: SESSION_PANE, title: "Windows install check", agent_kind: "claude", project: { workspace_id: PLACE.project, label: PLACE.label }, location: { kind: "checkout", label: PLACE.branch },
    state: "open", activity: "working", queue_position: null, now: "Running the installer", plan: null, question: null, summary: null, pull_requests: [], outputs: [file(model)], joined: false,
    reason: null, failure: null, ask: null, mark: "going", mark_read: false, machine: null, disconnected: false, changed_at_unix_ms: model.post.at + REPLIES_AFTER_MS, read: true, mission: null, workers: [], thread: 1, bot: MADE_BOT,
  };
}

function file(model: HideBotsModel): DeskGlanceFile {
  const path = `/practice/${PLACE.project}/install-check.md`;
  return { id: "install-check", kind: "doc", label: "install-check.md", thumb: null, seen: false, pr_state: null, device_id: "practice", checkout: `/practice/${PLACE.project}`, path, url: null, pane_id: SESSION_PANE, thread: 1, bot: MADE_BOT, opened_at_unix_ms: (model.post?.at ?? 0) + REPLIES_AFTER_MS };
}

function sections(model: HideBotsModel): HideBotSections {
  const listed = row(model);
  const card = session(model);
  const desk: DeskSection = {
    selection: SELECTION, agents: [CLAUDE],
    settings: { enabled: true, default_agent: "claude", location: "desk", cap: 4, threads_cap: 4, permission: "agent" },
    lane: { view_width: null, session_width: null },
    bots: model.bots.map((one) => (one.id === MADE_BOT ? { ...one, threads: listed ? 1 : 0, running: card ? 1 : 0 } : one)),
  };
  const thinking = listed?.state === "thinking" ? [1] : [];
  return {
    desk,
    threads: {
      rows: listed ? [listed] : [], more: false, live_rows: [], live_more: 0, sweep_rev: 0, counts: { asking: 0, active: thinking.length }, asking: [], active: thinking, unread: false, asks: [], unreadable: false,
      bots: model.bots.map((one) => ({ bot: one.id, unread: false, turn: false, counts: { asking: 0, active: one.id === MADE_BOT ? thinking.length : 0 }, more: false, parts: one.id === MADE_BOT ? parts(listed) : [] })),
    },
    jobs: { jobs: card ? [card] : [], workers: [], named: [], records: [], moved: [], glance: { sessions: card ? [SESSION_PANE] : [], files: card ? [file(model)] : [] } },
    mentions: { sessions: [], projects: [{ id: PLACE.project, name: PLACE.label, sessions: [] }], threads: listed ? [{ number: 1, bot: MADE_BOT, title: listed.title, state: listed.state }] : [] },
  };
}

/** The thread's page, as `read` answers it: the post, then the answer and the session it started. */
function page(model: HideBotsModel): DeskThreadPage | null {
  const listed = row(model);
  if (!listed || !model.post) return null;
  const card = session(model);
  const items: DeskItem[] = [{ kind: "user", id: 1, text: model.post.text, at_ms: model.post.at, mentions: [] }];
  if (card) items.push({ kind: "reply", id: 2, agent: "claude", text: REPLY, at_ms: model.post.at + REPLIES_AFTER_MS, state: "done", thought_ms: 1_800, mentions: [{ pane_id: SESSION_PANE, name: card.title, agent_kind: "claude", mark: "going" }], missions: [] });
  return {
    row: listed, agent: "claude", model: null, effort: null, head: { item: 1, text: model.post.text, mentions: [], attachments: [], at_unix_ms: model.post.at }, items, more: false,
    queued: [], queued_max: 8, queued_paused: false, queued_held: false, queued_cleared: null,
    spawned: card ? [{ job_id: card.id, pane_id: SESSION_PANE, card }] : [], cards: card ? [card] : [], records: [], gone_threads: [],
  };
}

const refused = (code: string): CallAnswer<unknown> => ({ ok: false, code });

/** Hide Bot's calls, answered as the core would: a bot made, a post in its room, its thread read or listed. */
function call(model: HideBotsModel, asked: DeskThreadCall): { model: HideBotsModel | null; answer: CallAnswer<unknown> } {
  if ("bot_create" in asked) {
    const name = asked.bot_create.name?.trim() ?? "";
    if (!name) return { model: null, answer: refused("desk_bot_name_empty") };
    // The same press sent again makes no second bot (its `intent`).
    if (made(model)) return { model: null, answer: { ok: true, value: { bot: MADE_BOT } } };
    return { model: { ...model, bots: [...model.bots, bot(MADE_BOT, name, { look: asked.bot_create.look ?? null, look_picked: asked.bot_create.look != null })] }, answer: { ok: true, value: { bot: MADE_BOT } } };
  }
  if ("send" in asked) {
    if (asked.send.thread !== undefined || asked.send.bot !== MADE_BOT || posted(model)) return { model: null, answer: refused("desk_thread_unavailable") };
    return { model: { ...model, post: { text: asked.send.text, at: Date.now() } }, answer: { ok: true, value: { thread: 1 } } };
  }
  if ("read" in asked) {
    const read = "thread" in asked.read && asked.read.thread === 1 ? page(model) : null;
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
  return { ...deskSnapshot([{ place: PLACE, model }], PLACE.project, nowMs), hideBot: sections(model) };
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
  // The session and file the answer made up, where 개요 lists them.
  examples: ["[data-desk-glance-session]", "[data-desk-glance-file]"],
};
