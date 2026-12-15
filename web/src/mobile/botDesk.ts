// A Hide Bot room and thread as the phone's frames carry them, in the shapes the desktop's parts draw
// (`DeskThreadList`, `DeskChat`), so the phone draws a bot with the desktop's own parts at its size and never a copy
// (web/AGENTS.md; operator 2026-12-07, mission-135). The phone is sent less than a window: a row's first post cut to its
// title and its files to their count, a thread's files by name, no session's pane outside a reply's chips; what it is
// not sent stays out of the shapes (no project, no size, no job's state), so nothing is drawn that the computer did not say.

import type { DeskItem, DeskJob, DeskTurnLine } from "../desk";
import type { DeskAttachment, DeskThreadOpener, DeskThreadRow } from "../snapshot";
import type { PhoneFileWire, PhoneItem, PhoneThreadPage, PhoneThreadRow } from "./protocol";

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

/** A local source still writes as the operator. Older computers omit the source. */
export function openerOf(row: { automation?: string; connection?: string; from?: string }): DeskThreadOpener {
  if (row.automation !== undefined) return { kind: "automation", id: row.automation, name: row.automation, day: "" };
  if (row.connection !== undefined) return { kind: "connection", id: row.connection, name: row.connection };
  return row.from ? { kind: "operator", from: row.from } : { kind: "operator" };
}

/** A room's row as the desktop's list draws it: its post, else its title, standing for the post, its last reply's line for the preview. */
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
  };
}

/** The notices the phone words; the others' answers (a sign-in, an install) are the desktop's, where they stay. */
const PHONE_NOTICES: ReadonlySet<string> = new Set(["preparing", "host_stopped", "resume_failed", "turn_failed", "attachments_gone", "command_left_out", "history_gap"]);

/** A word cut at the phone's limit ends in `…`, as a cut row's post does on the desktop. */
function cutWords(text: string, cut: boolean | undefined): string {
  return cut && !text.endsWith("…") ? `${text}…` : text;
}

/** A thread's page in the desktop conversation's shapes: its first post, its items and the job cards they name. */
export function deskPageOf(page: PhoneThreadPage, items: readonly PhoneItem[]): { first: { item: number; text: string; mentions: []; attachments: DeskAttachment[]; at_ms: number; replies: number; author: DeskThreadOpener }; items: DeskItem[]; jobs: Record<string, DeskJob> } {
  const shown = new Set(items.map((item) => item.id));
  const jobs: Record<string, DeskJob> = {};
  const desk = items.flatMap((item): DeskItem[] => {
    switch (item.kind) {
      case "user":
        return [{ kind: "user", id: item.id, text: cutWords(item.text, item.truncated), at_ms: item.at_ms, mentions: [], attachments: item.files.map(fileOf), ...(item.connection !== undefined || item.from !== undefined ? { author: openerOf(item) } : {}) }];
      case "reply":
        return [{ kind: "reply", id: item.id, agent: item.agent, text: cutWords(item.text, item.truncated), at_ms: item.at_ms, state: item.state, thought_ms: null, lines: replyLines(item.progress ?? [], shown), ...(item.progress_cut ? { lines_cut: 1 } : {}), ...(item.end ? { end: item.end } : {}), mentions: item.sessions, missions: item.missions, ...(item.automations ? { automations: item.automations } : {}) }];
      case "letter":
        return [{ kind: "letter", id: item.id, agent_id: "", pane_id: "", name: item.name, letter_kind: item.letter_kind, line: item.line, letter_id: String(item.id), at_ms: item.at_ms, agent_kind: item.agent_kind, mark: null }];
      case "handed":
        return [{ kind: "handed", id: item.id, agent_id: "", pane_id: "", name: item.name, project: null, letter_kind: item.letter_kind, line: item.line, letter_id: null, read: true, agent_kind: item.agent_kind, mark: null }];
      case "answered":
        return [{ kind: "answered", id: item.id, agent_id: null, pane_id: "", name: item.name, sent: item.sent, ...(item.answer ? { answer: item.answer } : {}), ...(item.words !== undefined ? { words: item.words } : {}), at_ms: item.at_ms }];
      case "session_end":
        return [{ kind: "session_end", id: item.id, agent_id: "", pane_id: "", name: item.name, end: item.end, turn: 0, at_ms: item.at_ms }];
      case "mission_answer":
        return [{ kind: "mission_answer", id: item.id, mission: item.mission, question: item.question, answer: item.answer, ...(item.option !== undefined ? { option: item.option } : {}), key: item.key, at_ms: item.at_ms }];
      case "ask":
        return [{ kind: "ask", id: item.id, question: item.question, choices: item.choices, session: item.session ? { agent_id: null, pane_id: "", name: item.session } : null, at_ms: item.at_ms, answer: item.answer, replaced: item.replaced, ...(item.screen ? { screen: "" } : {}) }];
      case "approval":
        return [{ kind: "approval", id: item.id, card: item.card, command: item.command, folder: null, reason: null, options: [], state: item.state, chosen: null, refusal: null }];
      case "notice":
        return PHONE_NOTICES.has(item.notice) ? [{ kind: "notice", id: item.id, notice: item.notice, agent: item.agent, detail: null }] : [];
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
  const author = openerOf(page.row);
  return {
    first: { item: page.head.item, text: cutWords(page.head.text, page.head.truncated), mentions: [], attachments: page.head.files.map(fileOf), at_ms: page.head.at_unix_ms, replies: page.row.replies, author },
    items: desk,
    jobs,
  };
}
