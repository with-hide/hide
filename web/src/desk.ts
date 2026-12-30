// Desk's screen values (PRD session-docs-and-assistant, Desk 1차): what the
// Desk room, its job cards, the Threads list and a thread draw. The wire's
// own shapes are `snapshot.ts`'s (the `desk`, `desk_live`, `desk_jobs` and
// `desk_mentions` sections), re-exported here under the names the parts use;
// the types below them are the screen's own. The parts take these values as
// props only; nothing here reads the store or the socket.
//
// The fields no section carries (marked `wire gap` below) are a thread's
// own, which the threads node reads from the session record.

import { BUILT_IN_PROFILE, itemLeft, ownAgentUsage } from "./agentProfiles";
import type { AgentUsage } from "./generated/hided-ws";
import type { SentChoice } from "./components/conversation/sending-ring";
import { sentenceIn } from "./markdownPlain";
import type { AgentRow, DeskAgent, DeskAgentId, DeskAgentState, DeskProfileRefusal, DeskAnswered, DeskAskKind, DeskItem, DeskOption, DeskOptionKind, DeskJob, DeskJobsSection, DeskMoved, DeskRecord, DeskMention as WireMention, DeskMission, DeskMissionMention, DeskNotice, DeskOutput, DeskOutputKind, DeskSection, DeskLiveTurn, DeskSessionChip, DeskStepKind, DeskThreadRow, PlanView, RowMark, SessionThreadFailure } from "./snapshot";

export type { DeskAgent, DeskAgentId, DeskRecord, DeskAgentState, DeskApprovalState, DeskChoice, DeskItem, DeskJob, DeskJobFailure, DeskJobState, DeskLive, DeskLocation, DeskMission, DeskMissionMention, DeskOption, DeskOptionKind, DeskOutput, DeskOutputKind, DeskPullRequest, DeskQueuedMessage, DeskTurnLine, DeskCompaction } from "./snapshot";

/** An agent, model, effort and profile a box picks, as it is drawn and sent; a profile of null is the built-in one, which the core leaves out of what it writes. */
export type DeskSelection = Omit<DeskSection["selection"], "profile"> & { profile?: string | null };

/** Whether Desk is switched on in Settings › 봇 (D-76, B41); before the section arrives it is not. */
export function deskOn(desk: DeskSection | null | undefined): boolean {
  return desk?.settings.enabled === true;
}
export type DeskSettings = DeskSection["settings"];

/** The most a typed conversation cap takes: every thread a store keeps (the core's `DESK_THREADS_CAP_MAX`, mission-135). */
export const DESK_THREADS_CAP_MAX = 1000;

/** The conversation cap the operator typed after `직접 입력`: a whole number from 1 to the most, else none, which keeps the cap as it was. */
export function typedThreadsCap(text: string): number | null {
  const typed = /^\d+$/.test(text.trim()) ? Number(text.trim()) : Number.NaN;
  return Number.isInteger(typed) && typed >= 1 && typed <= DESK_THREADS_CAP_MAX ? typed : null;
}
export type DeskNoticeKind = DeskNotice;
/** What an asking job waits on, each said with its own verb (B20): a question, a terminal's permission, a mission's decision, a plan to review, a call that stopped. */
export type DeskAsk = DeskAskKind;

/**
 * A mention as a chip draws it: the wire's, and for a session its status and agent, so its chip reads as a session does
 * everywhere; `spelt`, for a thread read from the reference a pane was given (`threadReference`), is how the words spell
 * it in place of `@thread(<n> <title>)`.
 */
export type DeskMention = WireMention & { mark?: RowMark | null; agent_kind?: string | null; spelt?: string };

/** A session a reply names, as its chip draws it: the token is its pane, as the reply's text spells it. */
export function chipMention(chip: DeskSessionChip): DeskMention {
  return { kind: "session", id: chip.pane_id, name: chip.name, mark: chip.mark, agent_kind: chip.agent_kind };
}

/**
 * A session as a chip names it: its status, its agent and its name (B26); a
 * session Hide does not know the state of has its name alone. `pane_id` is
 * where it runs, the place pressing its chip goes, when Hide knows it.
 */
export type DeskSessionRef = { name: string; mark: RowMark | null; agent_kind: string | null; pane_id?: string | null; nameIsLabel?: boolean };

/**
 * A delegated session's end as Hide tells its parent (operator decision 2026-12-03), drawn as one line in a thread and
 * in a pane's conversation: the session, whether it stopped rather than finished, why (`interrupted`, `error`, `limit`,
 * `exited`; null when it finished or the line gives none), and when, where Hide knows it.
 */
export type SessionEnd = { session: DeskSessionRef; stopped: boolean; reason: string | null; atMs: number | null };

/**
 * The keys a line kept before 2026-12-04 named after its text, by `PaneKey`'s names, where the line's cap may have cut
 * one short (`[en…`) or cut the rest after one (`[enter]…`, `[enter] …`), and those that only move a prompt's highlight.
 */
const OLD_KEYS = /^(.*?)((?:\s*\[(?:esc|enter|tab|shift-tab|up|down|left|right|backspace|ctrl-c)\])*)(\s*(?:\[[a-z-]*)?…)?$/s;
const MOVING_KEYS = new Set(["up", "down", "left", "right", "tab", "shift-tab", "backspace"]);

/**
 * What a bot's answered line says after `Hide Bot이 답함 ·` (B17, operator 2026-12-04): the text it typed, else what the
 * send did, for the reader to word, never a key's name and never a choice, which nothing establishes. A line kept
 * before 2026-12-04 has only `sent`, its text and then its keys as `[name]`, whole or cut by the line's cap: its text
 * when it has any, else what its first answering key did (Esc or Ctrl-C refused, Enter or a cut key picked), and
 * nothing (`null`, no line) for keys that only moved the highlight.
 */
export function answeredLine(item: { sent: string; answer?: DeskAnswered; words?: string }): { words: string } | { answer: DeskAnswered } | null {
  if (item.answer) return item.answer === "typed" && item.words ? { words: item.words } : { answer: item.answer };
  const old = OLD_KEYS.exec(item.sent);
  // A bare `…` after no key is the cap cutting the text itself, which stays as it is.
  if (!old || (!old[2] && !old[3]?.includes("["))) return { words: item.sent };
  const text = old[1]!.trim();
  if (text) return { words: text };
  const answering = Array.from(old[2]!.matchAll(/\[([a-z-]+)\]/g), (key) => key[1]!).find((key) => !MOVING_KEYS.has(key));
  if (answering === undefined) return old[3] ? { answer: "chose" } : null;
  return { answer: answering === "esc" || answering === "ctrl-c" ? "refused" : "chose" };
}

/** How a session's turn ended, as the core names it. */
export type SessionEndKind = Extract<DeskItem, { kind: "session_end" }>["end"];

/** An end Hide recorded, as the shared line draws it. */
export function sessionEnd(session: DeskSessionRef, end: SessionEndKind, atMs: number | null): SessionEnd {
  return { session, stopped: end !== "done", reason: end === "done" ? null : end, atMs };
}

/** A thread's end line as the shared line draws it. */
export function deskSessionEnd(item: Extract<DeskItem, { kind: "session_end" }>): SessionEnd {
  return sessionEnd({ name: item.name, mark: null, agent_kind: null, pane_id: item.pane_id }, item.end, item.at_ms);
}

/** The session a letter's line names, the one it went to or came from, from the line's own mark and agent. */
export function handedSession(item: Extract<DeskItem, { kind: "handed" | "letter" }>): DeskSessionRef {
  return { name: item.name, mark: item.mark, agent_kind: item.agent_kind, pane_id: item.pane_id };
}

/**
 * The Hide Bot thread a letter came from, when its sender is one: a thread writes as `hide:thread:<number>`, the one
 * identity it takes in the ledger (PRD Hide Bot 2 D-33, `Actor::desk_thread` in `hide-core/src/delivery/mod.rs`); null
 * for a session's name.
 */
export function letterThread(sender: string): number | null {
  const number = /^hide:thread:([1-9][0-9]*)$/.exec(sender)?.[1];
  return number === undefined ? null : Number(number);
}

/** Hide's sender name in the record, including the lowercase spelling of older bells. */
export function letterFromHide(from: string | null | undefined): boolean {
  return from === "Hide" || from === "hide";
}

/** Every card Desk has (D-86): its jobs, their missions' workers, and the other sessions its conversation names or opened beside it. */
export function laneCards(section: DeskJobsSection | null | undefined): DeskJob[] {
  if (!section) return [];
  return [...section.jobs, ...section.workers, ...section.named];
}

/** The card of the session a chip names: by its pane when the chip knows it, else by its name. */
export function cardOfSession(cards: readonly DeskJob[], session: DeskSessionRef): DeskJob | null {
  return cards.find((card) => (session.pane_id ? card.pane_id === session.pane_id : card.title === session.name)) ?? null;
}

/**
 * What Hide knows of a session a chip names, from its sidebar row and its
 * card (D-86): whether the sidebar still lists it, its row's name, mark and
 * agent, its card (the facts its hover card shows and the thread a press
 * opens), the time its row shows and its parent.
 */
export type SessionFacts = {
  listed: boolean;
  /** Where it runs now, the pane a press opens: its row's (a gone pane's session resumed in another pane is that pane's, `desk_jobs.moved`), the chip's own for a recorded session, null for one with nothing to open. */
  pane_id: string | null;
  /** The name its sidebar row shows, which a chip draws in place of the name the words wrote (an agent's reply may name it by an id). */
  name: string | null;
  mark: RowMark | null;
  agent_kind: string | null;
  card: DeskJob | null;
  /** When its row's time counts from (`last_prompt_at_unix_ms`). */
  since: number | null;
  parent: DeskSessionRef | null;
  /** What Hide's record keeps of a session the sidebar no longer lists (frame K): its chip draws it, a press opens it beside Desk read-only; null for a listed session or one with no record. */
  record: DeskRecord | null;
  /** The model and effort Hide started or switched a listed session with (`overview_graph.sessions`); absent when it knows neither. */
  run?: SessionRun | null;
};

/** What a session's card says it runs on after its agent's name; each part null while unknown. */
export type SessionRun = { model: string | null; effort: string | null };

/** A row as a chip names it. */
function rowSession(row: AgentRow): DeskSessionRef {
  return { name: row.identity_label, mark: row.mark, agent_kind: row.agent_kind, pane_id: row.pane_id };
}

/**
 * The job states that end a job for Desk: its session ended, or no pane is
 * coming for it until a failed or cancelled one is started again, or its tab
 * left Desk. Desk's room passes over such a job for the turn's next session,
 * a thread's list dims it with `×`, and its card is dimmed while its agent is
 * not at work or asking (`jobDimmed`).
 */
export const ENDED_JOB_STATES: ReadonlySet<DeskJob["state"]> = new Set<DeskJob["state"]>(["ended", "failed", "cancelled", "closed", "moved_out", "archived"]);

/**
 * Whether a job's agent is at work as Desk counts it: its row says it works,
 * whatever the job's place (moved out of Desk's group included). A job with
 * no row read says nothing of its agent; the place it holds is the core's.
 */
export function jobWorking(job: DeskJob): boolean {
  return job.activity === "working";
}

/** Whether a job card is dimmed: an ended job's, but a failed one's (see `ENDED_JOB_STATES`) and one whose agent still works or asks. */
export function jobDimmed(job: DeskJob): boolean {
  return ENDED_JOB_STATES.has(job.state) && job.state !== "failed" && job.activity !== "working" && job.activity !== "asking";
}

/**
 * The pane a chip's session runs in now: a gone pane whose session the core
 * found running in another pane is that pane (`desk_jobs.moved`), any other
 * pane itself.
 */
export function livePane(moved: readonly DeskMoved[] | undefined, pane: string): string {
  return moved?.find((one) => one.pane_id === pane)?.live_pane_id ?? pane;
}

/** What Desk's section says of the sessions whose pane is gone: their records and the ones running in another pane. */
export type GoneSessions = Pick<DeskJobsSection, "records" | "moved">;

/**
 * A chip's session as the sidebar and Desk's cards know it now (D-86): a
 * session named by its pane that no row has any more, and that runs in no
 * other pane, is not listed, so its chip draws its record or is dimmed; one
 * named only by a name no row carries is not known, and its chip keeps the
 * values it came with.
 */
export function sessionFacts(rows: ReadonlyMap<string, AgentRow>, cards: readonly DeskJob[], session: DeskSessionRef, gone: GoneSessions | null = null): SessionFacts | null {
  // A spawn's name is a label. Another session can take the name even when the spawned session has no destination.
  if (!session.pane_id && session.nameIsLabel) return null;
  const row = session.pane_id ? rows.get(livePane(gone?.moved, session.pane_id)) : [...rows.values()].find((one) => one.identity_label === session.name);
  if (!row) {
    if (!session.pane_id) return null;
    const record = gone?.records.find((one) => one.pane_id === session.pane_id) ?? null;
    return { listed: false, pane_id: record ? session.pane_id : null, name: record?.title ?? null, mark: null, agent_kind: record?.agent_kind ?? null, card: record ? recordCard(record) : null, since: record?.ended_at_unix_ms ?? null, parent: null, record };
  }
  const parent = row.lineage_parent_pane_id ? rows.get(row.lineage_parent_pane_id) : undefined;
  return {
    listed: true,
    pane_id: row.pane_id,
    name: row.identity_label,
    mark: row.mark,
    agent_kind: row.agent_kind,
    card: cardOfSession(cards, { ...session, pane_id: row.pane_id }),
    since: row.last_prompt_at_unix_ms ?? null,
    parent: parent ? rowSession(parent) : null,
    record: null,
  };
}

/** A wire path's last name (`/` between names on every system), as a card's ⌂ names a folder. */
function lastName(path: string): string {
  return path.replace(/\/+$/u, "").split("/").pop() || path;
}

/**
 * A record as the app's `SessionCard` draws a session (frame K, 나): ended
 * (`끝남` with the time since it ended), ⌂ its project and the folder it
 * worked in, its last result line, and its pull requests. Every fact is the
 * record's; one it does not keep is left out.
 */
export function recordCard(record: DeskRecord): DeskJob {
  const project = record.project ?? record.cwd;
  const folder = record.cwd ? lastName(record.cwd) : "";
  return {
    id: `record:${record.session.device_id}:${record.session.agent}:${record.session.session_id}`,
    agent_id: null,
    pane_id: record.pane_id,
    title: record.title,
    agent_kind: record.agent_kind,
    project: { workspace_id: null, label: project ? lastName(project) : "" },
    location: { kind: "checkout", label: folder },
    state: "closed",
    activity: "done",
    queue_position: null,
    now: record.line,
    plan: null,
    question: null,
    summary: record.line,
    pull_requests: record.pull_requests,
    outputs: [],
    outputs_more: false,
    joined: false,
    reason: null,
    failure: null,
    ask: null,
    mark: null,
    mark_read: false,
    machine: null,
    disconnected: false,
    changed_at_unix_ms: record.ended_at_unix_ms ?? 0,
    read: true,
    mission: null,
    workers: [],
    thread: null,
    bot: null,
  };
}

export type DeskApproval = Extract<DeskItem, { kind: "approval" }>;

/** The names a JSON-RPC peer gives its own errors; an agent's refusal arrives behind one, which says nothing to the operator. */
const WIRE_ERROR_NAME = /^(?:parse error|invalid request|method not found|invalid params|internal error)\s*:\s*/i;

/**
 * The agent's reason a turn failed, in plain words (B5): without the protocol's error name, and none at all when the
 * reply above the notice already says it, since a reason is shown once. `reply` is the reply the failed turn left.
 */
export function failureReason(detail: string | null, reply: string | null): string | null {
  const reason = detail?.replace(WIRE_ERROR_NAME, "").trim() ?? "";
  if (reason === "" || reply?.includes(reason)) return null;
  return reason;
}

/**
 * The longest line `거절…` takes, in UTF-16 units: three bytes each at most
 * outside the astral planes, so it stays under the core's 2048-byte refusal
 * cap (`MAX_REFUSAL_BYTES`) and the core never drops a line typed whole.
 */
export const DESK_REFUSAL_MAX = 600;

/**
 * The longest answer a bot's card takes in its own field (`직접 답하기`), in UTF-16 units: one line, well under the
 * core's 64 KiB cap on a reply (`MAX_MESSAGE_BYTES`).
 */
export const DESK_ANSWER_MAX = 2000;

/** The word Hide puts on one kind of the agent's options; `other` has none and shows the agent's own name. */
export type ApprovalWord = "reject" | "allow_always" | "allow_once";

/**
 * One button of a waiting card: the agent's option, and Hide's word for it,
 * or null where the agent's own name labels it. A null option is Hide's own
 * `거절…` on a card that offers no rejecting option, which ends the request
 * as ACP's `cancelled`, so no card waits on `중지`.
 */
export type ApprovalButton = { option: DeskOption | null; word: ApprovalWord | null };

const APPROVAL_WORD: Record<DeskOptionKind, ApprovalWord | null> = {
  reject_once: "reject",
  reject_always: "reject",
  allow_always: "allow_always",
  allow_once: "allow_once",
  other: null,
};

/** Where each word stands on the card, left to right: `거절…`, the agent's own others, `항상 허용`, `한 번 허용` last (D-92, frame A2 가). */
const BUTTON_ORDER: Record<ApprovalWord | "other", number> = { reject: 0, other: 1, allow_always: 2, allow_once: 3 };

/**
 * A waiting card's buttons (D-92): every option the agent offers, none left
 * out, ordered by `BUTTON_ORDER` and in the agent's order within a word. A
 * button reads Hide's word for its kind unless another option reads the same
 * word, as Claude's several `항상 허용` ways out of plan mode do; then each of
 * those reads the agent's own name, so they can be told apart.
 */
export function approvalButtons(options: readonly DeskOption[]): ApprovalButton[] {
  const words = options.map((option) => APPROVAL_WORD[option.kind]);
  const buttons: ApprovalButton[] = options
    .map((option, index) => {
      const word = words[index] ?? null;
      const shared = word !== null && words.filter((other) => other === word).length > 1;
      return { option, word: shared ? null : word, at: BUTTON_ORDER[word ?? "other"], index };
    })
    .sort((left, right) => left.at - right.at || left.index - right.index)
    .map(({ option, word }) => ({ option, word }));
  return options.some(rejects) ? buttons : [{ option: null, word: "reject" }, ...buttons];
}

/** Whether pressing the option refuses the request, which opens `거절…`'s one line first. */
export const rejects = (option: DeskOption) => option.kind === "reject_once" || option.kind === "reject_always";

/** Whether the button refuses the request: a rejecting option, or Hide's own `거절…`. */
export const refuses = ({ option }: ApprovalButton) => option === null || rejects(option);

/** One View of a session, before Desk keeps only its outputs (B30). */
export type SessionViewKind = "image" | "page" | "pr" | "markdown" | "pdf" | "html" | "code" | "diff" | "log" | "hide_ai";

// ---------- the thread (B25-B27) ----------

// A thread is the session read by `hide-session::thread` (PR 1902): ACP
// `session/update` values (`agent_client_protocol_schema::v1::SessionUpdate`)
// in record order, as they serialize: `sessionUpdate` names the variant and
// fields are camelCase. Only the variants and fields the thread draws are
// typed here. wire gap: the desk draft carries no thread; the threads node
// sends these pages.

/** ACP `ContentBlock`. */
export type AcpContentBlock =
  | { type: "text"; text: string; _meta?: AcpMeta }
  | { type: "image"; data: string; mimeType: string; uri?: string | null; _meta?: AcpMeta }
  | { type: "resource_link"; uri: string; name: string };

/**
 * Hide's own marks under `_meta.hide`: a message's origin, a letter's sender as written, its kind (one of
 * `LETTER_KINDS`, from its envelope or the doorbell's line) and, for a doorbell's line, the letter's first line it
 * names; a cut text or image; when a call or its result was written (Unix milliseconds); what an agent's own question
 * call asks (`question`, each question with the id its record gave it, if any) and, on its result, the operator's
 * answer to each question in order (`answers`), or, for a call an earlier page asked, each answer keyed as its record
 * named it (`answered`: by the question's id, its words, its place, or as the one answer of a call that asked one).
 */
export type AcpMeta = {
  hide?: {
    /** `interrupted`: an older computer's or device's mark for a turn the operator stopped, read as that turn's end. */
    origin?: "letter" | "interrupted";
    from?: string;
    kind?: string;
    summary?: string;
    truncated?: boolean;
    /** On a phone alone: what the picture of this piece is read back from the record by (`SentAttachment.record`). */
    picture?: string;
    at_ms?: number;
    question?: { text: string; choices: string[]; id?: string }[];
    answers?: (string | null)[];
    answered?: { id?: string; text?: string; index?: number; only?: true; answer: string }[];
    background_end?: BackgroundEnd;
    background_start?: BackgroundStart;
    /** Where the agent compacted its conversation (`Thread::compacted`), on a `tool_call_update` of its own. */
    compaction?: true;
    /** Where a turn was cut short and why (`Thread::turn_cut`), on a `tool_call_update` of its own. */
    turn_end?: { reason: TurnEndReason };
    /** Hide's ring for a delegated session's end (`hide_session::bell_line::end_notice`): the session, and why it stopped. */
    notice?: { name: string; stopped: boolean; reason: string | null };
    /** The folder a command ran in, as its record says it, under the machine's home as `~` (`Call::cwd`). */
    cwd?: string;
  };
} | null;

/**
 * Where an agent's background work ended, as its reader read it from the agent's own record
 * (`hide_session::thread::build::Thread::background_end`): how it ended, and each other value only when the record
 * carries it, its kind included; what it leaves out is taken from where the work started (`BackgroundStart`). The phone
 * is sent a failure's kind and result alone.
 */
export type BackgroundEnd = {
  kind?: BackgroundKind;
  result: "ended" | "failed" | "stopped";
  exit_code?: number;
  duration_ms?: number;
  description?: string;
  /** The call that started the work. */
  call?: string;
  tool_uses?: number;
};

export type BackgroundKind = "command" | "subagent" | "monitor";

/** The background work a call started, as its start said it, and whether its end was read since (`ThreadLine` `tool`). */
export type ToolBackground = { kind: BackgroundKind | null; description: string | null; ended: boolean };

/**
 * Where an agent's background work started, as its reader read it (`Thread::background_started`): an update of the
 * `bg:<task>` id the end takes, never drawn, whose values each come only when the record carries them.
 */
export type BackgroundStart = {
  kind?: BackgroundKind;
  description?: string;
  /** The call that started the work. */
  call?: string;
};

/** A letter's kind, as `hide letter send --kind` types it and its envelope or doorbell line names it. */
export const LETTER_KINDS = ["request", "reply", "report", "progress", "block", "watch"] as const;
export type LetterKind = (typeof LETTER_KINDS)[number];

/** A kind as a record or a command wrote it, or null for one this build does not know. */
export function letterKindOf(value: unknown): LetterKind | null {
  return (LETTER_KINDS as readonly unknown[]).includes(value) ? (value as LetterKind) : null;
}

/** ACP `ToolCallContent`. */
export type AcpToolCallContent =
  | { type: "content"; content: AcpContentBlock }
  | { type: "diff"; path: string; oldText?: string | null; newText: string; _meta?: AcpMeta }
  | { type: "terminal"; terminalId: string };

/** ACP `ToolCallStatus`. */
export type AcpToolCallStatus = "pending" | "in_progress" | "completed" | "failed";

/** ACP `ToolKind`. */
export type AcpToolKind = "read" | "edit" | "delete" | "move" | "search" | "execute" | "think" | "fetch" | "switch_mode" | "other";

/** ACP `ToolCall` fields; `ToolCallUpdate` carries any of them besides the id. */
export type AcpToolCallFields = {
  title?: string;
  kind?: AcpToolKind;
  status?: AcpToolCallStatus;
  content?: AcpToolCallContent[];
  locations?: { path: string; line?: number | null }[];
  rawInput?: unknown;
  rawOutput?: unknown;
  _meta?: AcpMeta;
};

/** ACP `PlanEntry`. */
export type AcpPlanEntry = { content: string; priority: "high" | "medium" | "low"; status: "pending" | "in_progress" | "completed" };

/** ACP `SessionUpdate`, the variants a thread holds. */
export type AcpSessionUpdate =
  | { sessionUpdate: "user_message_chunk"; content: AcpContentBlock; messageId?: string | null; _meta?: AcpMeta }
  | { sessionUpdate: "agent_message_chunk"; content: AcpContentBlock; messageId?: string | null; _meta?: AcpMeta }
  | { sessionUpdate: "agent_thought_chunk"; content: AcpContentBlock; messageId?: string | null; _meta?: AcpMeta }
  | ({ sessionUpdate: "tool_call"; toolCallId: string; title: string } & AcpToolCallFields)
  | ({ sessionUpdate: "tool_call_update"; toolCallId: string } & AcpToolCallFields)
  | { sessionUpdate: "plan"; entries: AcpPlanEntry[] };

/**
 * A `hide` call read as the Hide part it stands for (B26), keyed by the tool
 * call it replaces: a plan's steps, a new session's row, a letter's line, an
 * opened output, a mission's chip. wire gap: who reads a call into a part
 * (the threads node, from the call's `rawInput` command) and its fields.
 */
export type ThreadHidePart = (
  | { kind: "plan"; plan: PlanView }
  /** A new session this one handed work to. */
  | { kind: "spawn"; session: DeskSessionRef }
  /** A letter this session sent, to the other session, with its whole body and its kind. */
  | { kind: "letter"; peer: DeskSessionRef | null; body: string; letterKind: LetterKind | null }
  | { kind: "view"; output: DeskOutput; view_id: string | null }
  | { kind: "mission"; mission: DeskMission }
) & {
  /**
   * Where the part leads, by what names it in Hide rather than how it is
   * drawn: a session by its pane, else the agent id the record wrote; a View
   * by its id, else the target typed; a mission by its id. A new session, a
   * View or a mission one turn reaches again is one part
   * (`conversationTurns`); every letter is its own.
   */
  target: string;
};

/** Why a turn was cut short, in the core's words for a session's end (`SessionEndKind`): the operator's stop, an error, a usage limit. */
/** A session's end words for a turn cut short; `exited` only on a bot reply whose program ended under it. */
export type TurnEndReason = Exclude<SessionEndKind, "done">;

/** One drawn line of a thread, after chunks are joined and call updates folded into their call. */
export type ThreadLine =
  /**
   * `from` is the sender as the record wrote it, and `peer` is how the session reference draws it.
   * `letterKind` is the kind, and `summary` the first line a
   * doorbell's line names (the line itself is `text`); `end` the session end Hide's own doorbell line tells.
   * `sending` is on words this screen drew itself, before the record holds them: true until the computer took them, or what the person can do with ones that wait for them.
   */
  | { kind: "user"; id: string; message: string | null; text: string; images: AcpContentBlock[]; origin: "operator" | "letter"; from?: string; peer: DeskSessionRef | null; letterKind: LetterKind | null; summary: string | null; end: SessionEnd | null; atMs: number | null; sending?: boolean | SentChoice }
  /** `atMs` is when its record was written, when the record says (its first piece's time); a user line's too. */
  | { kind: "agent"; id: string; message: string | null; text: string; atMs: number | null; progress?: boolean }
  | { kind: "thought"; id: string; message: string | null; text: string }
  /**
   * `at` is the call's lasting place in its record, as a message line's `id` is (a call id alone repeats in a record
   * replaced at the same path); `startedAtMs` is when the session made the call, when its record says;
   * `subject` is what it worked on, read from its input or its first place
   * (a search's term, a file's path), whatever the agent's title says;
   * `awaitingInput` is a call whose agent sent its input empty, as an input still streaming starts
   * (claude-agent-acp titles such a command `Terminal`), until the input comes.
   * `background` is the work the call moved to the background, when the record says it started (`BackgroundStart`), and
   * whether the record has said it ended in the pages read; the input box's `도는 중` tray lists what is still running.
   * `cwd` is the folder a command ran in, when its record says it (`_meta.hide.cwd`), which a failed command shows.
   */
  | { kind: "tool"; id: string; at: string; title: string; toolKind: AcpToolKind; status: AcpToolCallStatus; input: string | null; subject: string | null; output: string | null; cwd: string | null; diffs: Extract<AcpToolCallContent, { type: "diff" }>[]; images: AcpContentBlock[]; startedAtMs: number | null; awaitingInput: boolean; cut?: boolean; background?: ToolBackground }
  | { kind: "plan"; id: string; entries: AcpPlanEntry[] }
  /**
   * The agent's own question call (Claude Code's `AskUserQuestion`, Codex's `request_user_input`,
   * Antigravity's `ask_question`, any call its reader marked `_meta.hide.question`): each question with its
   * choices and, once the operator answered, the answer; `status` is the call's.
   */
  | { kind: "question"; id: string; at: string; questions: ThreadQuestion[]; status: AcpToolCallStatus }
  /** `command` is what the session typed, when the call carries it; `at` is the call's lasting place, as a tool line's. */
  | { kind: "hide"; id: string; at: string; part: ThreadHidePart; command: string | null }
  /**
   * Where background work the session started ended (`BackgroundEnd`), at the place its record says, standing on its
   * own between the runs. `command` is the starting call's command and `durationMs` how long it ran: the record's own
   * time, else from the starting call's time to the end's, when the thread holds that call. `output` is what a
   * subagent handed back.
   */
  | { kind: "background"; id: string; at: string; end: BackgroundEnd & { kind: BackgroundKind }; command: string | null; durationMs: number | null; output: string | null; cut: boolean }
  /**
   * Where the agent compacted its conversation, at the place its record says: a divider between messages, the messages
   * before it kept as they were. `atMs` is when its record was written, when the record says.
   */
  | { kind: "compaction"; id: string; at: string; atMs: number | null }
  /**
   * Where a turn was cut short (operator 2026-12-06): the operator stopped it, or an error or the usage limit refused it,
   * as the agent recorded it. `atMs` is when its record says the turn ended, `null` where it says nothing of it (agy).
   */
  | { kind: "turn_end"; id: string; at: string; reason: TurnEndReason; atMs: number | null };

/** One question of a question call, as the question line draws it. */
export type ThreadQuestion = { text: string; choices: string[]; answer: string | null };

export type ThreadReadFailure = SessionThreadFailure;

/**
 * A shell call's command, the one input a thread shows: any other call's
 * input (an edit's whole file, a search's options) is already said by its
 * title, its diff or its output.
 */
/** An input with nothing in it yet: the empty object an input still streaming starts as, or empty words. */
function emptyInput(raw: unknown): boolean {
  if (raw === "") return true;
  return typeof raw === "object" && raw !== null && !Array.isArray(raw) && Object.keys(raw).length === 0;
}

/**
 * A shell call's command as its input keeps it under `command`, where every agent's reader and Desk's live calls put
 * it whichever word the agent used (`with_command` in `hide-session/src/calls.rs`); null where the input keeps none.
 */
function commandOf(raw: unknown): string | null {
  if (typeof raw === "string") return raw;
  if (typeof raw !== "object" || raw === null || Array.isArray(raw)) return null;
  const command = (raw as Record<string, unknown>).command;
  return typeof command === "string" ? command : null;
}

/** The input words that name what a call works on, in the order a reader trusts them: a term before a place. */
const SUBJECT_KEYS = ["pattern", "query", "q", "regex", "glob", "url", "path", "file_path", "filepath", "searchpath", "directorypath", "searchdirectory", "directory"];

/**
 * What a call works on, from the input its reader kept (a search's term, a
 * file's or a page's address), else its first place: every agent's reader
 * hands one or the other, some only the tool's name as its title.
 */
function subjectOf(raw: unknown, locations: AcpToolCallFields["locations"]): string | null {
  if (typeof raw === "object" && raw !== null) {
    const fields = new Map(Object.entries(raw).map(([key, value]) => [key.toLowerCase(), value]));
    for (const key of SUBJECT_KEYS) {
      const value = fields.get(key);
      if (typeof value === "string" && value.trim()) return value.trim();
    }
  }
  return locations?.[0]?.path ?? null;
}

const FILE_KINDS: ReadonlySet<AcpToolKind> = new Set(["read", "edit", "delete"]);

/**
 * A call in one line: a shell call as its command, a call on a file as the file (mockup v3 section 4: the kind's mark
 * already says read or edit), any other as its title followed by what it worked on when the title does not already
 * say it (`grep needle` where the reader titled it `grep`).
 */
export function callName(line: Extract<ThreadLine, { kind: "tool" }>): string {
  if (line.toolKind === "execute" && line.input) return line.input;
  if (FILE_KINDS.has(line.toolKind) && line.subject) return line.subject;
  return line.subject && !line.title.includes(line.subject) ? `${line.title} ${line.subject}`.trim() : line.title;
}

/** The most characters of a failed call's reason its line keeps; past it the reason ends in `…`. */
export const CALL_REASON_CHARS = 200;

/**
 * Why a call failed, as the first line of what it printed says (issue 3915): its first line with words in it, ending in `…`
 * where `CALL_REASON_CHARS` cut it or more lines follow; null when it printed nothing, so its line says `실패` alone.
 */
export function failedCallReason(output: string | null): string | null {
  const lines = (output ?? "").split(/\r?\n/);
  const at = lines.findIndex((line) => line.trim() !== "");
  if (at < 0) return null;
  const first = (lines[at] ?? "").trim();
  const more = lines.slice(at + 1).some((line) => line.trim() !== "");
  const kept = Array.from(first).slice(0, CALL_REASON_CHARS).join("");
  return kept.length < first.length || more ? `${kept}…` : kept;
}

function textOf(block: AcpContentBlock): string {
  return block.type === "text" ? block.text : "";
}

/** A session Hide cannot place: its name alone. */
const nameOnly = (name: string): DeskSessionRef => ({ name, mark: null, agent_kind: null });

/** The id of the line whose first update is named `update` (`threadLines`). */
export function lineIdOf(update: string): string {
  return `u${update}`;
}

/**
 * The lines a thread draws (B25): consecutive chunks of one kind and one
 * message id joined (chunks with no message id join each other), a call's
 * updates folded into the call (an update's content replaces the call's, as
 * ACP says), and a call the reader turned into a Hide part drawn as that part
 * instead (B26). `session` names a letter's sender as its chip draws it, and
 * `ids` each update by a name a page read in above does not move
 * (`threadConversation`), so a message line keeps its id as the record grows.
 */
export function threadLines(updates: readonly AcpSessionUpdate[], parts: Readonly<Record<string, ThreadHidePart>> = {}, session: (name: string) => DeskSessionRef = nameOnly, ids: readonly string[] = []): ThreadLine[] {
  const lines: ThreadLine[] = [];
  const calls = new Map<string, Extract<ThreadLine, { kind: "tool" }>>();
  // Where background work started, by its `bg:` id, until the first end after it takes it: the one join of an end to
  // its start, over every page this thread holds, so what a line says never depends on where a page begins.
  const starts = new Map<string, { start: BackgroundStart; atMs: number | null }>();
  // Each stop drawn from the result of the call that stopped the work, which names no starting call, by its `bg:` id: a
  // notice of the same stop may follow and does name it (a subagent Claude Code stopped at work), wherever a page begins.
  const stops = new Map<string, Extract<ThreadLine, { kind: "background" }>>();
  const questions = new Map<string, Extract<ThreadLine, { kind: "question" }>>();
  // Each question call's questions' ids as its record gave them, to find the one an answer names by id.
  const askedIds = new Map<string, (string | null)[]>();
  const answer = (line: Extract<ThreadLine, { kind: "question" }>, fields: AcpToolCallFields) => {
    if (fields.status !== undefined) line.status = fields.status;
    const answers = fields._meta?.hide?.answers;
    if (answers) line.questions = line.questions.map((question, at) => ({ ...question, answer: answers[at] ?? question.answer }));
    // Answers a later page read for this call come keyed; one that names no question leaves every answer as it was.
    const answered = fields._meta?.hide?.answered;
    const ids = askedIds.get(line.id) ?? [];
    if (answered) {
      line.questions = line.questions.map((question, at) => {
        const hit = answered.find((one) => (one.id !== undefined ? one.id === ids[at] : one.text !== undefined ? one.text === question.text : one.only ? line.questions.length === 1 : one.index === at));
        return hit ? { ...question, answer: hit.answer } : question;
      });
    }
  };
  const fold = (line: Extract<ThreadLine, { kind: "tool" }>, fields: AcpToolCallFields) => {
    if (fields.title !== undefined) line.title = fields.title;
    if (fields.kind !== undefined) line.toolKind = fields.kind;
    if (fields._meta?.hide?.cwd !== undefined) line.cwd = fields._meta.hide.cwd;
    if (fields.status !== undefined) line.status = fields.status;
    if (fields.rawInput !== undefined) {
      line.input = commandOf(fields.rawInput);
      line.awaitingInput = emptyInput(fields.rawInput);
    }
    if (fields.rawInput !== undefined || fields.locations !== undefined) line.subject = subjectOf(fields.rawInput, fields.locations) ?? line.subject;
    if (fields.content !== undefined) {
      line.diffs = fields.content.filter((item): item is Extract<AcpToolCallContent, { type: "diff" }> => item.type === "diff");
      const blocks = fields.content.flatMap((item) => (item.type === "content" ? [item.content] : []));
      const words = blocks.map(textOf).filter(Boolean).join("\n");
      line.output = words || null;
      line.images = blocks.filter((block) => block.type === "image");
    }
  };
  updates.forEach((update, index) => {
    // A message line is named by its first update: its lasting name where the caller has one, else its place.
    const id = lineIdOf(ids[index] ?? String(index));
    const last = lines.at(-1);
    const message = "messageId" in update ? (update.messageId ?? null) : null;
    switch (update.sessionUpdate) {
      case "user_message_chunk": {
        const hide = update._meta?.hide;
        // A computer or a device from before the end mark sends the stop as the agent's own words marked
        // `interrupted`: it is the same turn's end, never the operator's message.
        if (hide?.origin === "interrupted") {
          lines.push({ kind: "turn_end", id: `turn_end:${id}`, at: id, reason: "interrupted", atMs: hide.at_ms ?? null });
          return;
        }
        const origin = hide?.origin ?? "operator";
        const from = hide?.from ?? undefined;
        if (last?.kind === "user" && last.origin === origin && last.message === message && last.from === from) {
          last.text += textOf(update.content);
          if (update.content.type === "image") last.images.push(update.content);
        } else {
          const atMs = hide?.at_ms ?? null;
          const notice = hide?.notice;
          const end = notice ? { session: session(notice.name), stopped: notice.stopped, reason: notice.reason, atMs } : null;
          const line: ThreadLine = { kind: "user", id, message, text: textOf(update.content), images: update.content.type === "image" ? [update.content] : [], origin, from, peer: from === undefined ? null : session(from), letterKind: letterKindOf(hide?.kind), summary: hide?.summary ?? null, end, atMs };
          lines.push(line);
        }
        return;
      }
      case "agent_message_chunk":
      case "agent_thought_chunk": {
        if (update.sessionUpdate === "agent_thought_chunk") {
          if (last?.kind === "thought" && last.message === message) last.text += textOf(update.content);
          else lines.push({ kind: "thought", id, message, text: textOf(update.content) });
          return;
        }
        if (last?.kind === "agent" && last.message === message) last.text += textOf(update.content);
        else lines.push({ kind: "agent", id, message, text: textOf(update.content), atMs: update._meta?.hide?.at_ms ?? null });
        return;
      }
      case "tool_call": {
        const recorded = update._meta?.hide?.background_end;
        if (recorded) {
          const started = starts.get(update.toolCallId);
          starts.delete(update.toolCallId);
          const kind = recorded.kind ?? started?.start.kind;
          // An end that does not say its kind (a canceled Antigravity task) waits for the page that holds its start.
          if (kind === undefined) return;
          const callId = recorded.call ?? started?.start.call;
          const end = { ...recorded, kind, call: callId, description: recorded.description ?? started?.start.description };
          const call = callId === undefined ? undefined : calls.get(callId);
          if (call) call.background = { kind, description: end.description ?? null, ended: true };
          const endedAt = update._meta?.hide?.at_ms;
          const startedAt = call?.startedAtMs ?? started?.atMs;
          const durationMs = end.duration_ms ?? (endedAt != null && startedAt != null && endedAt >= startedAt ? endedAt - startedAt : null);
          const blocks = (update.content ?? []).flatMap((item) => (item.type === "content" ? [item.content] : []));
          const output = blocks.map(textOf).join("\n");
          const cut = blocks.some((block) => block.type === "text" && block._meta?.hide?.truncated === true);
          const told = stops.get(update.toolCallId);
          stops.delete(update.toolCallId);
          // The notice names the call that started the run it ends: another one is work continued since, stopped again.
          if (told && recorded.result === "stopped" && recorded.call !== undefined && recorded.call === (told.end.call ?? recorded.call)) {
            // The same stop told again keeps its one line and place, and adds what only this telling says.
            Object.assign(told, { end: { ...told.end, ...recorded }, durationMs: recorded.duration_ms ?? told.durationMs, output: output || null, cut });
            return;
          }
          const line: Extract<ThreadLine, { kind: "background" }> = { kind: "background", id: update.toolCallId, at: id, end, command: call?.input ?? null, durationMs, output: output || null, cut };
          if (recorded.result === "stopped" && recorded.call === undefined) stops.set(update.toolCallId, line);
          lines.push(line);
          return;
        }
        const part = parts[update.toolCallId];
        if (part) {
          lines.push({ kind: "hide", id: update.toolCallId, at: id, part, command: commandOf(update.rawInput) });
          return;
        }
        const asked = update._meta?.hide?.question;
        if (asked?.length) {
          const line: Extract<ThreadLine, { kind: "question" }> = { kind: "question", id: update.toolCallId, at: id, questions: asked.map((question) => ({ text: question.text, choices: question.choices, answer: null })), status: "pending" };
          askedIds.set(update.toolCallId, asked.map((question) => question.id ?? null));
          answer(line, update);
          questions.set(update.toolCallId, line);
          lines.push(line);
          return;
        }
        const line: Extract<ThreadLine, { kind: "tool" }> = { kind: "tool", id: update.toolCallId, at: id, title: update.title, toolKind: "other", status: "pending", input: null, subject: null, output: null, cwd: null, diffs: [], images: [], startedAtMs: update._meta?.hide?.at_ms ?? null, awaitingInput: false };
        fold(line, update);
        calls.set(update.toolCallId, line);
        lines.push(line);
        return;
      }
      case "tool_call_update": {
        // A compaction is an update of no call: a screen that does not know the mark finds no call for it and draws nothing.
        if (update._meta?.hide?.compaction) {
          lines.push({ kind: "compaction", id: update.toolCallId, at: id, atMs: update._meta.hide.at_ms ?? null });
          return;
        }
        // A turn's cut is an update of no call too, so a screen that does not know the mark draws nothing for it.
        const cut = update._meta?.hide?.turn_end;
        if (cut) {
          lines.push({ kind: "turn_end", id: update.toolCallId, at: id, reason: cut.reason, atMs: update._meta?.hide?.at_ms ?? null });
          return;
        }
        const start = update._meta?.hide?.background_start;
        if (start) {
          starts.set(update.toolCallId, { start, atMs: update._meta?.hide?.at_ms ?? null });
          const call = start.call === undefined ? undefined : calls.get(start.call);
          if (call && !call.background?.ended) call.background = { kind: start.kind ?? null, description: start.description ?? null, ended: false };
          return;
        }
        const asked = questions.get(update.toolCallId);
        if (asked) answer(asked, update);
        const line = calls.get(update.toolCallId);
        if (line) fold(line, update);
        return;
      }
      case "plan":
        lines.push({ kind: "plan", id, entries: update.entries });
        return;
    }
  });
  return lines;
}

// ---------- rules ----------

/** The kinds a session's View list contributes to 결과물 (D-65, B30); code, diffs, logs and Hide AI's names stay out. */
export function outputKindOf(kind: SessionViewKind): DeskOutputKind | null {
  switch (kind) {
    case "image":
      return "image";
    case "page":
      return "page";
    case "pr":
      return "pr";
    case "markdown":
    case "pdf":
    case "html":
      return "doc";
    case "code":
    case "diff":
    case "log":
    case "hide_ai":
      return null;
  }
}

/**
 * A message split at its mentions (B18): each mention's own token in the
 * text (`@session(<id> <name>)` for a Desk message, `@name` in a session's
 * words) becomes the mention, the longest token first, so a name with spaces
 * or a path in it is read whole.
 */
export function mentionParts(text: string, mentions: readonly DeskMention[], token: (mention: DeskMention) => string): (string | DeskMention)[] {
  const tokens = mentions.map((mention) => ({ mention, token: token(mention) })).sort((a, b) => b.token.length - a.token.length);
  const parts: (string | DeskMention)[] = [];
  let plain = "";
  let at = 0;
  while (at < text.length) {
    const hit = text[at] === "@" ? tokens.find((one) => text.startsWith(one.token, at)) : undefined;
    if (!hit) {
      plain += text[at];
      at += 1;
      continue;
    }
    if (plain) parts.push(plain);
    plain = "";
    parts.push(hit.mention);
    at += hit.token.length;
  }
  if (plain) parts.push(plain);
  return parts;
}

/**
 * What the working line says an agent does now (feedback 1 c3): a short word
 * from a closed set, Desk's by what its newest call does (`DeskStepKind`), and a
 * session's by its newest line.
 */
export type WorkingPhase = "loading" | "waiting" | "thinking" | "answering" | "editing" | DeskStepKind;

/** What a working line reads of a running turn: all a phone is sent of one (`bot_turns`). */
export type LiveTurnFacts = Pick<DeskLiveTurn, "text" | "started_at_ms" | "loading" | "step"> & Partial<Pick<DeskLiveTurn, "sent_at_ms">>;

/**
 * A Hide Bot thread's working line: its word, the place in the seat line it says, when its time counts from, and Hide
 * AI's line for the turn (`line`), which the line says in place of the word once it came (PRD bot-thread-analysis D-07, B6).
 */
export type ThreadTurnLine = { phase: WorkingPhase; since: number | null; place?: number; line?: string };

/**
 * What a Hide Bot thread's working line says (mission-132), counted from when its message was sent: `불러오는 중` while
 * its seat's process opens or it is about to take a seat, `대기 n번째` while it waits in the seat line, then what its
 * agent does; nothing while a card asks the operator, its agent cannot take the message (`blocked`), or nothing runs.
 * `sent` is when the message that waits was sent, null when no message waits. While its agent works, Hide AI's line for
 * the turn (`working_line`, the turn start's line a session's working line says) stands in place of the word once it came,
 * with the same time (PRD bot-thread-analysis D-07, B6); a seat's wait and its opening keep their words.
 */
export function threadTurnLine(live: LiveTurnFacts | null, row: Pick<DeskThreadRow, "state" | "wait" | "blocked" | "working_line">, asks: boolean, sent: number | null): ThreadTurnLine | null {
  if (asks) return null;
  const line = row.working_line ? { line: row.working_line } : {};
  if (live) return live.loading ? { phase: "loading", since: live.sent_at_ms ?? live.started_at_ms } : { phase: deskPhase(live.step, live.text || null), since: live.sent_at_ms ?? live.started_at_ms, ...line };
  if (row.state === "waiting" && row.blocked === null) return row.wait !== null ? { phase: "waiting", since: sent, place: row.wait } : { phase: "loading", since: sent };
  if (row.state === "thinking") return { phase: "thinking", since: null, ...line };
  return null;
}

/** Desk's turn as the working line says it: the step its newest call does, else answering once it has written, else thinking. */
export function deskPhase(step: DeskStepKind | null | undefined, text: string | null): WorkingPhase {
  return step ?? (text ? "answering" : "thinking");
}

/** A mission mention as a Desk answer's text holds it. */
export const markedMission = (mission: DeskMissionMention) => `@mission(${mission.id} ${mission.title})`;

/** A mention as a Desk message's text holds it, or as the words it was read from spell it (`spelt`). */
export const markedMention = (mention: DeskMention) => mention.spelt ?? `@${mention.kind}(${mention.id} ${mention.name})`;

/** A mention as a session's own words say it. */
export const namedMention = (mention: DeskMention) => `@${mention.name}`;

/**
 * Every mention token a Desk message's text holds (`markedMention`), and a reply's mission and automation tokens
 * (`@mission(<id> <title>)`, `@automation(<id> <name>)`, PRD bot-automation B7): its kind and what is between its brackets.
 */
const MARKED = /@(session|project|thread|mission|automation)\(([^)]*)\)/g;

/**
 * The name a marked mention's chip shows, read from the token alone (`<id> <name>`), for words read without their
 * mentions: a session's and a thread's id hold no space, and a project's id is its path, whose last folder is its
 * name, so a path or a name with spaces still splits where the chip's name starts.
 */
function markedName(kind: string, inside: string): string {
  if (kind === "project") {
    for (let at = inside.indexOf(" "); at >= 0; at = inside.indexOf(" ", at + 1)) {
      const path = inside.slice(0, at);
      const name = inside.slice(at + 1);
      if (path === name || path.endsWith(`/${name}`) || path.endsWith(`\\${name}`)) return name;
    }
  }
  const space = inside.indexOf(" ");
  return space < 0 ? inside : inside.slice(space + 1);
}

/** A code span holding one session's, project's or thread's mention and nothing else, as an agent quotes the token it was taught. */
const QUOTED_MENTION = /`(@(?:session|project|thread)\([^)`\n]*\))`/g;

/** `text` with each mention an agent quoted as code (`` `@session(<id> <name>)` ``, `` `@thread(<n> <title>)` ``) unquoted, so it is drawn as its chip. */
export function unquotedMentions(text: string): string {
  return text.replace(QUOTED_MENTION, "$1");
}

/**
 * A Hide Bot thread's reference as a pane is given it (`threadReference`, `@<bot> #<n> <title> (thread <n>, device
 * <id>)`): the number its name says, the title after it, the number and the device its address says.
 */
const THREAD_REFERENCE = /@[^@\n]*?#(\d+)(?: ([^\n]*?))? \(thread (\d+), device ([^\s()]+)\)/g;

/**
 * The mentions a text names (`markedMention`): the line's own, which know a session's state and agent, then each other
 * session, project or thread token its words hold, read from the token alone (`markedName`), so words that came with
 * no list of mentions (an agent's text, a letter's body, a reply whose list missed one) still draw their chips; a
 * session Hide cannot place is its name alone, as its chip draws one it does not know (operator 2026-12-04). A thread's
 * reference (`THREAD_REFERENCE`) is its chip too when its device is `here`, this window's machine, whose core keeps
 * that number; one of another device keeps its words, since the same number there is another thread (mission-132).
 */
export function textMentions(text: string, own: readonly DeskMention[], here: string | null = null): DeskMention[] {
  const seen = new Set(own.map(markedMention));
  const found = [...own];
  for (const match of text.matchAll(MARKED)) {
    const [token, kind, inside] = [match[0], match[1]!, match[2]!];
    // A mission's and an automation's chips are drawn from the reply's own lists (`DeskReply`).
    if ((kind !== "session" && kind !== "project" && kind !== "thread") || seen.has(token)) continue;
    seen.add(token);
    const name = markedName(kind, inside);
    const id = name === inside ? inside : inside.slice(0, inside.length - name.length - 1);
    // A thread is named by its number; other words in its brackets are not one.
    if (kind === "thread" && !/^\d+$/.test(id)) continue;
    found.push({ kind, id, name });
  }
  if (!here) return found;
  for (const match of text.matchAll(THREAD_REFERENCE)) {
    const [spelt, named, title, number, device] = [match[0], match[1]!, match[2] ?? "", match[3]!, match[4]!];
    if (named !== number || device !== here || seen.has(spelt)) continue;
    seen.add(spelt);
    found.push({ kind: "thread", id: number, name: title, spelt });
  }
  return found;
}

/**
 * A Desk message's words with each mention token as the name its chip shows, for a line that draws words alone (a
 * thread row's last reply, drawing ①), where a chip has no place and the token's id or path would read as noise.
 */
export function mentionWords(text: string): string {
  return text.replace(MARKED, (_, kind: string, inside: string) => markedName(kind, inside));
}

/** An agent Desk cannot be given (B4, D-79): one Settings › Agents switched off. One not ready or not signed in can be picked and says so (B6). */
export function agentPickable(agent: DeskAgent): boolean {
  return agent.state !== "off";
}

/**
 * One line of a bot box's agent menu (mission-132), what the start panel's agent menu lists for a pane (`StartItem`,
 * PRD agent-profiles-phase2 D-01): an agent with one of its profiles on this machine, `default` its built-in one,
 * `name` the profile's name (null for the built-in one), `left` the weekly percent left of its account (null where it
 * is not known), `refused` why a bot cannot take it now, the core's one judgment.
 */
export type DeskAgentLine = { agent: DeskAgentId; profile: string; name: string | null; badge: string | null; left: number | null; refused: DeskProfileRefusal | null };

/**
 * The agent menu's lines (mission-132): each agent with its built-in line first, then the profiles this machine lists
 * for it, in its order, as the start panel's menu lists them (`startItems`); `showLeft` is false while no agent has a
 * profile of its own, when the menu is the agents alone, as before profiles. `usage` is this machine's read, which a
 * bot runs on (D-08).
 */
export function deskAgentLines(agents: readonly DeskAgent[], usage: { nodes: { agents: AgentUsage[] }[] } | null, now = Date.now()): { lines: DeskAgentLine[]; showLeft: boolean } {
  const lines = agents.flatMap((agent): DeskAgentLine[] => {
    const row = ownAgentUsage(usage, agent.id);
    const builtIn: DeskAgentLine = { agent: agent.id, profile: BUILT_IN_PROFILE, name: agent.who ?? null, badge: null, left: itemLeft(row, BUILT_IN_PROFILE, now), refused: null };
    return [builtIn, ...(agent.profiles ?? []).map((profile) => ({ agent: agent.id, profile: profile.id, name: profile.name, badge: profile.name, left: itemLeft(row, profile.id, now), refused: profile.refused }))];
  });
  return { lines, showLeft: lines.some((line) => line.profile !== BUILT_IN_PROFILE) };
}

/** A picked line's profile as a selection keeps it: null for the built-in one. */
export function keptProfile(profile: string): string | null {
  return profile === BUILT_IN_PROFILE ? null : profile;
}

/** The menu value of an agent's line: the agent and its profile, the built-in one for a selection that names none. */
export function deskLineKey(agent: DeskAgentId, profile: string | null | undefined): string {
  return `${agent}/${profile ?? BUILT_IN_PROFILE}`;
}

/** What the agent bar says beside an agent (D-81, B44): a ready agent's sign-in as Settings › Agents reads it, nothing while that is unread; otherwise its state. */
export type DeskAgentWord = Exclude<DeskAgentState, "ready"> | "signed_in" | "signed_out";

/** Whether the core takes a message to an agent in `state`: a ready one, or one whose adapter the message fetches and waits for (PRD external-connections B44); the core's `desk_takes_message`. */
export function deskTakesMessage(state: DeskAgentState | undefined): boolean {
  return state === "ready" || state === "not_fetched" || state === "preparing" || state === "install_failed" || state === "node_missing";
}

export function deskAgentWord(agent: DeskAgent): DeskAgentWord | null {
  if (agent.state !== "ready") return agent.state;
  if (agent.signed_in === null) return null;
  return agent.signed_in ? "signed_in" : "signed_out";
}

/** A turn as a question Hide found looks in it: every piece of the agent's words, in order (`ConversationTurn`). */
type WordsOfTurn = { texts: readonly Extract<ThreadLine, { kind: "agent" }>[] };

/** The agent's words written no later than `atUnixMs`, newest first, the later in the conversation first among lines of one time. */
function answersBy(turns: readonly WordsOfTurn[], atUnixMs: number): Extract<ThreadLine, { kind: "agent" }>[] {
  return turns
    .flatMap((turn) => turn.texts)
    .filter((line) => line.atMs !== null && line.atMs <= atUnixMs)
    .reverse()
    .sort((a, b) => (b.atMs ?? 0) - (a.atMs ?? 0));
}

/** A place in a message: where the sentence a question asks stands in it, or the whole message. */
export type AskSentence = { from: number; to: number };

/**
 * Whether the question line can take the operator to where a question was
 * asked (Doop N3 가), the one place that decides it: `found`, with the message
 * and what of it to light; `unknown` while the record is being read or holds
 * pages before the ones read, which a press reads first; `gone` once every
 * page is read and no answer was written by the time Hide found the question
 * (the agent started a new record, or the record was cut short), a row a
 * press does nothing on.
 *
 * Time decides whether the message is there: the agent's words written no
 * later than the question was found (`_meta.hide.at_ms`), or than a later
 * answer asked it again in the sentence it keeps now (`quoted_at_unix_ms`),
 * every piece of them, since none is folded away. The agent's own
 * sentence only decides what of it to light: the newest of them that holds
 * the sentence, lit at the sentence, since the core checked it against the
 * turn's answer messages together; when none holds it as the core read it (a
 * reader that writes the message a little differently), the newest of them,
 * lit whole. A question kept before its sentence was goes to the newest of
 * them with no sentence lit. What is lit is measured in the words as drawn
 * (`unquotedMentions`), so a quoted mention before it moves nothing.
 */
export function askPlace(turns: readonly WordsOfTurn[], ask: { at_unix_ms: number; quote?: string; quoted_at_unix_ms?: number }, { olderLeft, settled }: { olderLeft: boolean; settled: boolean }):
  | { state: "found"; line: Extract<ThreadLine, { kind: "agent" }>; sentence: AskSentence | null }
  | { state: "unknown" | "gone" } {
  const answers = answersBy(turns, ask.quoted_at_unix_ms ?? ask.at_unix_ms);
  const newest = answers[0];
  if (newest) {
    if (!ask.quote) return { state: "found", line: newest, sentence: null };
    for (const line of answers) {
      const sentence = sentenceIn(unquotedMentions(line.text), ask.quote);
      if (sentence) return { state: "found", line, sentence };
    }
    return { state: "found", line: newest, sentence: wholeOf(unquotedMentions(newest.text)) };
  }
  return { state: olderLeft || !settled ? "unknown" : "gone" };
}

/** The whole of a message's text, its white space at either end left out. */
function wholeOf(text: string): AskSentence {
  return { from: text.length - text.trimStart().length, to: text.trimEnd().length };
}
