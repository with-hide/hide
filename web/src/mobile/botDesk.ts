// A Hide Bot room and thread as the phone's frames carry them, in the shapes the desktop's parts draw
// (`ThreadLines`, `DeskChat`), so the phone draws a bot with the desktop's own parts at its size and never a copy
// (web/AGENTS.md; operator 2026-12-07, mission-135). The phone is sent less than a window: a row's first post cut to its
// title and its files to their count, a thread's files by name, no session's pane outside a reply's chips; what it is
// not sent stays out of the shapes (no project, no size, no job's state), so nothing is drawn that the computer did not say.

import { useMemo } from "react";
import type { DeskItem, DeskJob, DeskTurnLine } from "../desk";
import { withDeviceBots, type TalkBotFace } from "../deviceBots";
import { usePhone } from "./store";
import type { BotNames } from "../botTalk";
import { replyWriter, type StartMessage } from "../components/desk/origin-quote";
import type { DeskAttachment, DeskThreadOpener, DeskThreadRow } from "../snapshot";
import type { PhoneBot, PhoneFileWire, PhoneItem, PhoneThreadPage, PhoneThreadRow } from "./protocol";

const NO_PHONE_BOTS: readonly PhoneBot[] = [];

/** The phone's bots, and the ones of the devices its computer opens, as a thread's lines, rows, head and messages read their faces and names (`TalkBots`, PRD bot-to-bot-talk 3). */
export function usePhoneTalkBots(): readonly TalkBotFace[] {
  const bots = usePhone((s) => s.bots?.bots ?? NO_PHONE_BOTS);
  const devices = usePhone((s) => s.bots?.device_bots);
  return useMemo(() => withDeviceBots(bots.map((bot) => ({ id: bot.id, default: bot.default, name: bot.name, look: bot.look, photo: null })), devices), [bots, devices]);
}

export const PHONE_TALK_BOTS = { useBots: usePhoneTalkBots };

/** A file the phone knows by its name alone: the computer keeps its bytes and path, so its tile shows no size. */
export const UNSENT_BYTES = -1;

/**
 * A sent file as the desktop's parts take it: its stored name stands as its path, which the parts read a picture back by
 * (`sentAttachment`); a name alone, from a computer before stored names, is a file with no picture to read.
 */
function fileOf(file: PhoneFileWire): DeskAttachment {
  if (typeof file === "string") return { name: file, bytes: UNSENT_BYTES, path: "" };
  return { name: file.name, bytes: UNSENT_BYTES, path: file.stored ?? "" };
}

/** A local source still writes as the operator; a message's own `author` says a bot or an automation wrote it. Older computers omit both. */
export function openerOf(row: { author?: DeskThreadOpener; automation?: string; connection?: string; from?: string }): DeskThreadOpener {
  if (row.author) return row.author;
  if (row.automation !== undefined) return { kind: "automation", id: row.automation, name: row.automation, day: "" };
  if (row.connection !== undefined) return { kind: "connection", id: row.connection, name: row.connection };
  return row.from ? { kind: "operator", from: row.from } : { kind: "operator" };
}

/**
 * The newer of two copies of a thread's row: the `bots` frame's, which follows the row live (its state moves without its
 * revision), unless the page's was read at a later revision (a talk's count moves it); one when the other is missing.
 */
export function newerRow<R extends { rev: number }>(frame: R | null | undefined, page: R | null | undefined): R | null {
  if (!frame) return page ?? null;
  if (!page) return frame;
  return page.rev > frame.rev ? page : frame;
}

/** A thread's row as the desktop's parts draw it: its post, else its title, standing for the post, its last reply's line for the preview. */
export function deskRowOf(row: PhoneThreadRow): DeskThreadRow {
  const source = row.source ?? row.outside;
  return {
    number: row.number,
    bot: row.bot,
    opener: openerOf(row),
    ...(source ? { source } : {}),
    ...(row.origin ? { origin: row.origin } : {}),
    at_unix_ms: row.at_unix_ms,
    last_at_unix_ms: row.last_at_unix_ms,
    moved_at_unix_ms: row.moved_at_unix_ms ?? row.last_at_unix_ms,
    // Told to no phone.
    projects: [],
    running: 0,
    waiting_since_unix_ms: null,
    ...(row.last_reply_at_unix_ms !== undefined ? { last_reply_at_unix_ms: row.last_reply_at_unix_ms } : {}),
    agent: row.agent,
    title: row.title,
    // The post as it was sent (B5); a Mac before the post rode the row sends its first line as the title.
    text: row.text ?? row.title,
    text_cut: false,
    ...(row.working_line ? { working_line: row.working_line } : {}),
    files: row.files,
    attachments: [],
    preview: row.line,
    summary: null,
    replies: row.replies,
    sessions: row.sessions,
    state: row.state,
    wait: row.wait,
    unread: row.unread,
    mark: row.mark,
    mark_read: row.mark_read,
    blocked: row.blocked,
    ...(row.limit ? { limit: row.limit } : {}),
    ...(row.stop_settled ? { stop_settled: true } : {}),
    ...(row.lead ? { lead: row.lead } : {}),
    ...(row.in_room ? { in_room: row.in_room } : {}),
    ...(row.participants ? { participants: row.participants } : {}),
    ...(row.talk ? { talk: row.talk } : {}),
    ...(row.device_bots ? { device_bots: row.device_bots } : {}),
    ...(row.reconnecting ? { reconnecting: row.reconnecting } : {}),
    rev: row.rev,
  };
}

/**
 * A reply's lines as the desktop keeps them: the words it wrote between its steps (`progress`, each an
 * `agent_message_chunk` the computer read from its record) and, after a block, the item that came next on its rail, so
 * the desktop's reader (`deskRows`) puts that item inside the reply where it came. An item the page does not hold is
 * left to stand on its own.
 */
function replyLines(progress: readonly { text: string; before?: number }[], shown: ReadonlySet<number>): DeskTurnLine[] {
  const lines: DeskTurnLine[] = [];
  progress.forEach((block, index) => {
    lines.push({ kind: "tool", at: 0, call: { sessionUpdate: "agent_message_chunk", content: { type: "text", text: block.text } } });
    const next = progress[index + 1];
    if (block.before !== undefined && next?.before !== block.before && shown.has(block.before)) lines.push({ kind: "item", at: 0, id: block.before });
  });
  return lines;
}

/** The job card a session the thread started stands for, from the three things the phone is sent of it. */
function jobOf(item: Extract<PhoneItem, { kind: "job" }>): DeskJob {
  return {
    id: `phone-job-${item.id}`,
    agent_id: null,
    pane_id: null,
    title: item.title ?? "",
    agent_kind: item.agent_kind ?? "",
    project: { workspace_id: null, label: "" },
    location: { kind: "checkout", label: "" },
    state: "open",
    activity: null,
    queue_position: null,
    now: null,
    plan: null,
    question: null,
    summary: null,
    pull_requests: [],
    outputs: [],
    outputs_more: false,
    joined: false,
    reason: null,
    failure: null,
    ask: null,
    mark: item.mark,
    mark_read: false,
    machine: null,
    disconnected: false,
    changed_at_unix_ms: 0,
    read: true,
    mission: null,
    workers: [],
    thread: null,
    bot: null,
  };
}

/** The notices the phone words; the others' answers (a sign-in, an install) are the desktop's, where they stay. */
const PHONE_NOTICES: ReadonlySet<string> = new Set(["preparing", "host_stopped", "resume_failed", "turn_failed", "attachments_gone", "command_left_out", "restart_in_room", "switch_failed", "history_gap"]);
/** A guest's coming and going, drawn by its bot when the computer names it (PRD bot-to-bot-talk 3). */
const GUEST_NOTICES: ReadonlySet<string> = new Set(["guest_joined", "guest_left"]);

/** A word cut at the phone's limit ends in `…`, as a cut row's post does on the desktop. */
function cutWords(text: string, cut: boolean | undefined): string {
  return cut && !text.endsWith("…") ? `${text}…` : text;
}

/** A post as the desktop conversation's head draws it. */
type FirstPost = { item: number; text: string; mentions: []; attachments: DeskAttachment[]; at_ms: number; replies: number; author: DeskThreadOpener };

/**
 * A page's first post as its conversation heads with it, null where the page's head is drawn elsewhere or holds no words (contract
 * B5, B24): the message of the bot's conversation the thread started from, which its quote draws, the words the bot opened it with
 * (`OpeningWords`), and a conversation whose older posts were moved into it. `lasting`: a bot's conversation, whose first message
 * stands only once no earlier page remains.
 */
export function firstPostOf(page: PhoneThreadPage, more: boolean, lasting: boolean): FirstPost | null {
  const { head } = page;
  // A thread a bot's call opened heads with that call as the bot's message (PRD bot-to-bot-talk 3); any other bot's opening words stand in its quote.
  if ((lasting && more) || head.is_start || (head.author?.kind === "bot" && !page.row.talk) || (head.text === "" && head.files.length === 0)) return null;
  return { item: head.item, text: cutWords(head.text, head.truncated), mentions: [], attachments: head.files.map(fileOf), at_ms: head.at_unix_ms, replies: lasting || page.start ? 0 : page.row.replies, author: head.author ?? openerOf(page.row) };
}

/** The message a thread started from, as its quote reads it; null for one that started from none, or whose message is gone. */
export function startOf(page: PhoneThreadPage): StartMessage | null {
  const { start } = page;
  return start ? { item: start.item, author: start.author, text: cutWords(start.text, start.truncated), mentions: [], attachments: start.files.map(fileOf), at_unix_ms: start.at_unix_ms } : null;
}

/** The conversation's item `item` as the message a new thread starts from; null while the phone does not hold it. */
export function startFrom(items: readonly DeskItem[], first: FirstPost | null, item: number, bot: PhoneBot, names: BotNames): StartMessage | null {
  if (first?.item === item) return { item, author: first.author, text: first.text, mentions: [], attachments: first.attachments, at_unix_ms: first.at_ms };
  const held = items.find((one) => one.id === item);
  if (held?.kind === "user") return { item, author: held.author ?? { kind: "operator" }, text: held.text, mentions: held.mentions, attachments: held.attachments ?? [], at_unix_ms: held.at_ms };
  return held?.kind === "reply" ? { item, author: { kind: "bot", ...replyWriter(held, bot, names) }, text: held.text, mentions: [], attachments: [], at_unix_ms: held.at_ms } : null;
}

/**
 * An older computer's posts as messages of the room (contract B25): its bots keep a list of posts, each the start of one thread, so a
 * post is a message named by its thread's number, whose line stands under it; its files are known by their count alone.
 */
export function postsOf(rows: readonly PhoneThreadRow[], files: (count: number) => string): DeskItem[] {
  return rows.map((row): DeskItem => ({ kind: "user", id: row.number, text: row.text ?? row.title, at_ms: row.at_unix_ms, mentions: [], attachments: row.files > 0 ? [{ name: files(row.files), bytes: UNSENT_BYTES, path: "" }] : [], author: openerOf(row) }));
}

/**
 * The operator's words already turned into the desktop's shape, by the item the computer sent, so a page that moves keeps
 * each message it still holds the same and `DeskUserMessage` draws it once. A reply is made again each time: its lines
 * read which other items the page holds.
 */
const userShapes = new WeakMap<PhoneItem, DeskItem>();

/** A page's items in the desktop conversation's shapes, with the job cards they name. */
export function deskItemsOf(items: readonly PhoneItem[]): { items: DeskItem[]; jobs: Record<string, DeskJob> } {
  const shown = new Set(items.map((item) => item.id));
  const jobs: Record<string, DeskJob> = {};
  const desk = items.flatMap((item): DeskItem[] => {
    switch (item.kind) {
      case "user": {
        const kept = userShapes.get(item);
        if (kept) return [kept];
        const made: DeskItem = { kind: "user", id: item.id, text: cutWords(item.text, item.truncated), at_ms: item.at_ms, mentions: [], attachments: item.files.map(fileOf), ...(item.spoken ? { spoken: true } : {}), ...(item.call ? { call: item.call } : {}), ...(item.author !== undefined || item.connection !== undefined || item.from !== undefined ? { author: openerOf(item) } : {}) };
        userShapes.set(item, made);
        return [made];
      }
      case "reply":
        return [{ kind: "reply", id: item.id, agent: item.agent, text: cutWords(item.text, item.truncated), at_ms: item.at_ms, state: item.state, thought_ms: null, steps: {}, lines: replyLines(item.progress ?? [], shown), ...(item.progress_cut ? { lines_cut: 1 } : {}), ...(item.end ? { end: item.end } : {}), mentions: item.sessions, missions: item.missions, ...(item.automations ? { automations: item.automations } : {}), ...(item.automation_drafts ? { automation_drafts: item.automation_drafts } : {}), ...(item.automation_threads ? { automation_threads: item.automation_threads } : {}), ...(item.changed_automations ? { changed_automations: item.changed_automations } : {}), ...(item.bot ? { bot: item.bot } : {}) }];
      case "letter":
        return [{ kind: "letter", id: item.id, agent_id: "", pane_id: "", name: item.name, letter_kind: item.letter_kind, line: item.line, letter_id: String(item.id), at_ms: item.at_ms, agent_kind: item.agent_kind, mark: null, ...(item.thread !== undefined ? { thread: item.thread } : {}) }];
      case "handed":
        return [{ kind: "handed", id: item.id, agent_id: "", pane_id: "", name: item.name, project: null, letter_kind: item.letter_kind, line: item.line, letter_id: null, read: true, agent_kind: item.agent_kind, mark: null, ...(item.thread !== undefined ? { thread: item.thread } : {}) }];
      case "answered":
        return [{ kind: "answered", id: item.id, agent_id: null, pane_id: "", name: item.name, sent: item.sent, ...(item.answer ? { answer: item.answer } : {}), ...(item.words !== undefined ? { words: item.words } : {}), at_ms: item.at_ms }];
      case "session_end":
        return [{ kind: "session_end", id: item.id, agent_id: "", pane_id: "", name: item.name, end: item.end, turn: 0, at_ms: item.at_ms }];
      case "mission_answer":
        return [{ kind: "mission_answer", id: item.id, mission: item.mission, question: item.question, answer: item.answer, ...(item.option !== undefined ? { option: item.option } : {}), key: item.key, at_ms: item.at_ms }];
      case "ask":
        return [{ kind: "ask", id: item.id, question: item.question, choices: item.choices, session: item.session ? { agent_id: null, pane_id: "", name: item.session } : null, at_ms: item.at_ms, answer: item.answer, replaced: item.replaced, ...(item.screen ? { screen: "" } : {}), ...(item.bot ? { bot: item.bot } : {}), ...(item.lost ? { lost: item.lost } : {}) }];
      case "approval":
        return [{ kind: "approval", id: item.id, card: item.card, command: cutWords(item.command, item.truncated), folder: item.folder ?? null, reason: item.reason ?? null, options: item.options ?? [], state: item.state, chosen: item.chosen ?? null, ...(item.answer ? { answer: item.answer } : {}), refusal: item.refusal ?? null, ...(item.runs ? { runs: item.runs } : {}), ...(item.plan_runs ? { plan_runs: item.plan_runs } : {}), ...(item.bot ? { bot: item.bot } : {}) }];
      case "notice":
        if (GUEST_NOTICES.has(item.notice)) return item.detail ? [{ kind: "notice", id: item.id, notice: item.notice, agent: item.agent, detail: item.detail }] : [];
        // The computer names the bot and the code of a message that never reached it (PRD bot-other-device 5), and the bot whose call was taken back.
        if (item.notice === "bot_refused" || item.notice === "seats_full" || item.notice === "bot_held") return [{ kind: "notice", id: item.id, notice: item.notice, agent: item.agent, detail: item.detail ?? null, ...(item.bot ? { bot: item.bot } : {}) }];
        return PHONE_NOTICES.has(item.notice) ? [{ kind: "notice", id: item.id, notice: item.notice, agent: item.agent, detail: null, ...(item.limit ? { limit: item.limit } : {}) }] : [];
      case "switched":
        return [{ kind: "profile", id: item.id, name: null, agent: item.agent }];
      case "topic":
        return [{ kind: "topic", id: item.id, at_ms: item.at_ms }];
      case "job": {
        if (!item.title) return [];
        const job = jobOf(item);
        jobs[job.id] = job;
        return [{ kind: "job", id: item.id, job_id: job.id }];
      }
      default:
        // A kind a later computer adds is passed by.
        return [];
    }
  });
  return { items: desk, jobs };
}
