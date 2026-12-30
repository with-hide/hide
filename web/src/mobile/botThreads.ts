// Hide Bot's conversations and threads on the phone (PRD Hide Bot 2 B36, B37, B46): one
// `bot_thread` per call, answered by one `bot_thread_result` to this phone
// alone, as the desktop window's `desk_thread_call` is. A page is
// read when it opens and again when its row's `rev` moves; older items and a
// bot's older threads are read on a press. A bot's lasting conversation is a thread with a page of its
// own (`botTalk`), held beside the thread opened from it. A message leaves its box at the
// press and goes under one request and key however often it is sent, so the core takes it once;
// one whose link was lost is asked about by its key and goes once the link is back (`later.ts`).

import { sameParts, takenParts, type SentParts } from "../sentParts";
import { translate } from "../i18n/translator";
import { keepAnswered } from "../answeredHere";
import { answeredElsewhere } from "../components/desk/post-menu";
import { answeredThread, type DeskQuote } from "../deskQuote";
import { startBox, stoppedBox, withStopped, type BotPick, type DeskDraft, type ThreadStart } from "../deskBoxes";
import { outgoing } from "../deskComposer";
import type { TalkMoreAnswer } from "../components/desk/bot-talk";
import { keepThreadWindow } from "../threadHistory";
import type { DeskAgentId } from "../snapshot";
import type { FoundItems, BotSelect, BotThreadCall, PhoneItem, PhoneMessage, PhoneThreadPage, PhoneThreadRow, PhoneThreadsPage, PhoneThreadStopped, ServerFrame } from "./protocol";
import { MAX_FRAME_BYTES, STAGE_CHARS } from "./protocol";
import { keepWords } from "./keptBoxes";
import { settledPrefix, settleIfCurrent, settleThread, waits as waitsForAnswer } from "./keptTalk";
import { newerRow } from "./botDesk";
import { giveBack } from "./giveBack";
import { heldRow, joinedDraft, patch, setBotDraft, startSent, threadLeft, usePhone, type BotDraft, type BotPage, type BotRoomOlder } from "./store";
import { answered, keepForLater, nextToGo, resume, sendAsked, sentFull, takeBack as takeBackAsked, type Way } from "./later";
import { botPlace, botShown, changed, isUnsure, newSentId, pressedAt, sentBox, taken, withSent, type SentMessage } from "./sentWords";
import { dropFilesOf, filesTaken, messageParts, moveFiles, replyFiles, reuploadFiles, sendFiles, sentFilesTaken } from "./uploads";

/** Sends a message; `tap`: the person pressed it just now, which the phone answers with a tap. */
type Send = (message: PhoneMessage, tap?: boolean) => boolean;

let sendMessage: Send = () => false;
let requestId: () => string = () => crypto.randomUUID();
let tapFelt: () => void = () => undefined;

/** Where messages go, how a request is named and how the phone answers a press, set once by the connection (as `bindUploads`). */
export function bindBotThreads(send: Send, newRequestId: () => string, tap: () => void = () => undefined): void {
  sendMessage = send;
  tapFelt = tap;
  requestId = newRequestId;
}

/**
 * The box a send leaves from: a bot's conversation, a new thread from a message of it, a thread's reply, or a card's answer; a
 * `post` is a new thread in the room of a computer whose bots keep no conversation.
 */
type StartBox = { kind: "start"; bot: string; start: ThreadStart };
export type BotBox = { kind: "talk"; bot: string } | StartBox | { kind: "post"; bot: string } | { kind: "reply"; thread: number } | { kind: "answer"; thread: number; ask: number; way: "choice" | "direct"; /** Pressed over its bot's main box, not in the thread. */ main?: boolean };

export function boxKey(box: BotBox): string {
  switch (box.kind) {
    case "talk":
    case "post":
      return `bot:${box.bot}`;
    case "start":
      return startBox(box.start);
    case "reply":
      return `thread:${box.thread}`;
    case "answer":
      return `ask:${box.thread}:${box.ask}`;
  }
}

type Waiting =
  | { kind: "after"; thread: number; cursor: number }
  | { kind: "read"; thread: number; before: number | null; refresh: boolean; rowsRev: number | null; /** The held pages, which end before the thread does, give way to the page read. */ anew?: true }
  | { kind: "list"; bot: string; rowsRev: number | null }
  | RoomRefresh
  | { kind: "threads"; settle: (page: PhoneThreadsPage | null) => void }
  | { kind: "find"; thread: number; term: string }
  | { kind: "send"; from: BotBox; box: string; sent: Unanswered; unanswered: string }
  /** `새 주제로 시작`, which the core settles once however often it is pressed: its divider comes back with the page. */
  | { kind: "topic" }
  /** `지금 전달`: the thread's page says what became of the message. */
  | { kind: "deliver" }
  /** `3번 더` on a talk's last question (PRD bot-to-bot-talk 4), or `다시 시도` on a thread that stopped: whether the core took it. */
  | { kind: "more"; settle: (answer: TalkMoreAnswer) => void }
  /** ■ on a thread's turn, with the row it had then: a thread that leaves takes its row with it. */
  | { kind: "stop"; thread: number; row: PhoneThreadRow | null }
  /** The word that this phone's box holds what ■ gave back: unanswered, the message stays in the conversation too. `left`: the thread leaves with it, for `start`'s page or its bot's. */
  | { kind: "stop_taken"; thread: number; left: { bot: string; start: ThreadStart | null } | null }
  /** An answer to approval card `id` of a thread, whose page says how it was answered. */
  | { kind: "approval"; thread: number; id: number }
  /** Whether the core has message `id`, by its key alone (`later.ts`). */
  | { kind: "has"; id: number; box: BotBox }
  /** Whether the core took the new thread's press `sent`, by its intent alone; `then` is what was pressed since, sent once it did not. */
  | { kind: "receipt"; from: StartBox; box: string; sent: Unanswered; unanswered: string; then: Pressed | null };

/** One press of a box as it was then: what is written after it is the next message's. */
type Pressed = { text: string; draft: BotDraft | undefined; agent: DeskAgentId | null };

/** One scan of the changed rows, sharing the ordinary list's page and byte limits. */
type RoomRefresh = { kind: "refresh"; bot: string; since: number | null; rev: number };

/** The calls sent that hided has not answered, by request id; a lost connection answers none of them. */
const waiting = new Map<string, Waiting>();

/** A send no answer settled: a press again on the same words and files in its box goes under the same id and intent. */
type Unanswered = SentParts<BotDraft | undefined> & { text: string; agent: DeskAgentId | null; requestId: string; intent: string | null; spoken?: boolean };

/**
 * How many boxes keep an unanswered send. None is forgotten while unanswered, since the core may have taken it: at the cap a
 * press again of one of them still goes, and a new send waits, refused `unanswered_full`, until one of them is answered.
 */
export const UNANSWERED_MAX = 16;

/**
 * The sends that got no answer, by computer and box, so a send from another box in between does not change this box's id and
 * intent: the core may have taken the first one before the link dropped, and the same id and intent make it take it once.
 */
const unanswered = new Map<string, Unanswered>();

/** Forgets every send no answer settled, as a load of the page does; for tests. */
export function forgetUnanswered(): void {
  unanswered.clear();
}

function unansweredKey(box: string): string {
  return `${usePhone.getState().room ?? ""}|${box}`;
}


function call(id: string, message: BotThreadCall, what: Waiting, tap = true): boolean {
  if (!sendMessage({ type: "bot_thread", request_id: id, call: message }, tap)) return false;
  waiting.set(id, what);
  return true;
}

/** Where a thread's page is held: the open bot's conversation apart from the one thread open over it. */
type Slot = "botTalk" | "botPage";

/** The page held of thread `thread`, and where; null while none is. */
function heldPage(thread: number): { slot: Slot; page: BotPage } | null {
  const state = usePhone.getState();
  for (const slot of ["botTalk", "botPage"] as const) {
    const page = state[slot];
    if (page?.thread === thread) return { slot, page };
  }
  return null;
}

/** Holds `page`, and in the one change lets go of the messages this phone drew that it shows (`sentWords.ts`). */
function putPage(slot: Slot, page: BotPage): void {
  patch({ [slot]: page, sent: botShown(usePhone.getState().sent, threadBoxKey(page.thread), page) });
}

/** The bot whose conversation thread `thread` is, with its rows' revision now; null for an ordinary thread. */
function talkOf(thread: number): { bot: string; rowsRev: number | null } | null {
  const bot = usePhone.getState().bots?.bots.find((one) => one.conversation?.number === thread);
  return bot ? { bot: bot.id, rowsRev: bot.rows_rev ?? null } : null;
}

/** Continue from the last visible item when the newer edge was trimmed. */
export function readLater(thread: number, cursor: number): void {
  for (const request of waiting.values()) {
    if (request.kind === "after" && request.thread === thread) return;
  }
  call(requestId(), { read: { thread, after: cursor } }, { kind: "after", thread, cursor });
}

/** Reads the open thread's newest page, or the page before item `before`; one read per thread and window at a time. */
export function readThread(thread: number, before: number | null = null, refresh = false): boolean {
  for (const pending of waiting.values()) {
    if (pending.kind === "read" && pending.thread === thread && pending.before === before) {
      pending.refresh ||= refresh;
      return true;
    }
  }
  const held = heldPage(thread);
  if (before !== null && held) patch({ [held.slot]: { ...held.page, olderReading: true, olderFailed: false } });
  return call(requestId(), { read: before === null ? { thread } : { thread, before } }, { kind: "read", thread, before, refresh: false, rowsRev: talkOf(thread)?.rowsRev ?? null });
}

/** Whether thread `thread`'s newest page is on its way. */
export const threadReads = (thread: number): boolean => [...waiting.values()].some((pending) => pending.kind === "read" && pending.thread === thread && pending.before === null);

/** Reads the newest page in place of the held ones, which end before the thread does (`newer`): the way back to its end. */
export function readNewest(thread: number): boolean {
  return call(requestId(), { read: { thread } }, { kind: "read", thread, before: null, refresh: false, rowsRev: talkOf(thread)?.rowsRev ?? null, anew: true });
}

/**
 * The open thread's page: read when the thread opens, and again once its row's `rev` moved past the page's or a read failed;
 * a page that is current is kept. `talk`: it is the open bot's conversation, held apart.
 */
export function openThreadPage(thread: number, rev: number | null, refresh = false, talk = false): void {
  const slot: Slot = talk ? "botTalk" : "botPage";
  const page = usePhone.getState()[slot];
  if (page?.thread !== thread) patch({ [slot]: { thread, page: null, state: "reading", stale: false, older: [], olderMore: null, olderReading: false, olderFailed: false } });
  else if (!refresh && page.page && page.state === "ok" && !page.stale && !page.copy && page.page.row.rev === rev) return settleIfCurrent(usePhone.getState(), thread);
  readThread(thread, null, true);
}

/** A `list` from the bot's newest thread back: no thread number reaches it. */
const NEWEST = Number.MAX_SAFE_INTEGER;

/**
 * Reads a bot's threads page by page (B36): the first read from its newest, each next one below the oldest the last answer
 * carried. The frame's rows are not the cursor: it may keep an old live thread and leave out newer ended ones.
 */
export function readOlderRows(bot: string): boolean {
  if ([...waiting.values()].some((pending) => pending.kind === "list" && pending.bot === bot)) return true;
  const state = usePhone.getState();
  const older = state.botRoomOlder;
  const rowsRev = state.bots?.bots.find((one) => one.id === bot)?.rows_rev ?? null;
  const kept: BotRoomOlder = older?.bot === bot ? older : { bot, rows: [], more: true, cursor: null, reading: false, failed: false, rowsRev, refreshFailed: false };
  const sent = call(requestId(), { list: { bot, before: kept.cursor ?? NEWEST } }, { kind: "list", bot, rowsRev });
  patch({ botRoomOlder: { ...kept, reading: sent, failed: !sent } });
  return sent;
}

function readRoomChanges(refresh: RoomRefresh, before: number): boolean {
  const { bot, since } = refresh;
  return call(requestId(), { list: { bot, before, ...(since === null ? {} : { since }) } }, refresh);
}

/** One page of a bot's threads by when each last moved, or of those `find` names; null when it could not be read. The list that asked holds it (`botThreadPages.ts`). */
export function readThreads(threads: Extract<BotThreadCall, { threads: unknown }>["threads"]): Promise<PhoneThreadsPage | null> {
  return new Promise((settle) => {
    if (!call(requestId(), { threads }, { kind: "threads", settle })) settle(null);
  });
}

/** The find bar over thread `thread`: a term not searched yet, or one that found nothing, is searched by the computer; else the next older hit (`1`) or newer (`-1`) is shown, round from either end. */
export function findInThread(thread: number, term: string, by: -1 | 1): void {
  const held = usePhone.getState().botFind;
  const find = held?.thread === thread && held.section.term === term ? held : null;
  if (find?.section.searching) return;
  if (find && find.hits.length > 0) {
    const index = ((find.section.index - 1 + by + find.hits.length) % find.hits.length) + 1;
    return patch({ botFind: { ...find, press: find.press + 1, section: { ...find.section, index } } });
  }
  if (!call(requestId(), { find: { thread, term } }, { kind: "find", thread, term })) return;
  patch({ botFind: { thread, hits: [], press: held?.press ?? 0, section: { generation: 0, term, index: 0, total: 0, truncated: false, searching: true } } });
}

/** Only list replies update the room's cached rows, independently of the thread page. */
export function refreshRoomRows(bot: string, rev: number): void {
  const older = usePhone.getState().botRoomOlder;
  if (older?.bot !== bot || older.reading || older.rowsRev === rev) return;
  if ([...waiting.values()].some((pending) => pending.kind === "refresh" && pending.bot === bot)) return;
  if (older.rows.length === 0) return patch({ botRoomOlder: { ...older, rowsRev: rev } });
  const before = older.rows.reduce((newest, row) => Math.max(newest, row.number + 1), 0);
  // When the core's revisions start over, read the whole visible range once.
  const since = older.rowsRev !== null && older.rowsRev < rev ? older.rowsRev : null;
  const refreshFailed = !readRoomChanges({ kind: "refresh", bot, since, rev }, before);
  if (refreshFailed !== older.refreshFailed) patch({ botRoomOlder: { ...older, refreshFailed } });
}

/** The message a send makes, with the stages of the box's files; `fits` says whether it is one phone message hided reads. */
export function sendCall(box: BotBox, text: string, intent: string | null, stages: readonly string[], agent: DeskAgentId | null = null, spoken = false, to: readonly string[] = []): BotThreadCall {
  const rest = { ...(intent ? { intent } : {}), ...(agent ? { continue_with: agent } : {}), ...(stages.length > 0 ? { stages: [...stages] } : {}), ...(spoken ? { spoken: true as const } : {}), ...(to.length > 0 ? { to: [...to] } : {}) };
  switch (box.kind) {
    case "talk":
      // A message calling another bot opens a new thread under it that bot leads, as the desktop's room sends it (PRD bot-to-bot-talk 3).
      return to.length > 0 ? { send: { bot: box.bot, start: "new", text, ...rest } } : { send: { bot: box.bot, source: "conversation", text, ...rest } };
    case "start":
      return { send: { bot: box.bot, start: box.start, text, ...rest } };
    case "post":
      return { send: { bot: box.bot, text, ...rest } };
    case "reply":
      return { send: { thread: box.thread, text, ...rest } };
    case "answer":
      return { send: { thread: box.thread, text, ask: box.ask, way: box.way } };
  }
}

/** Asks whether the message sent from `box` under `intent` was taken: the thread it is in, or `not_known`, and nothing is sent. A computer before `inputs` is asked by a message with no words, which it answers by the key before it refuses it. */
function knownCall(box: BotBox, intent: string | null): BotThreadCall {
  const asked = sendCall(box, "", intent, []);
  return "send" in asked && usePhone.getState().inputs !== null ? { send: { ...asked.send, known: true } } : asked;
}
/** The refusals that say so. */
const NEVER_CAME: ReadonlySet<string | undefined> = new Set(["not_known", "message_size"]);

/** `sent` naming the card its box's question has, so of several standing over the box its words answer that one alone, and whether a thread was answered in its bot's main conversation (`main`), null to a computer that takes no such word. */
function answering(sent: BotThreadCall, quote: DeskQuote | undefined, main: boolean | null): BotThreadCall {
  if (!("send" in sent)) return sent;
  return { send: { ...sent.send, ...(quote?.card !== undefined ? { ask: quote.card, way: "direct" as const } : {}), ...(main !== null && sent.send.thread !== undefined ? { from_conversation: main } : {}) } };
}

/** Whether `text` from `box`, with `files` files, fits one message hided reads (`MAX_FRAME_BYTES`). */
export function botSendFits(box: BotBox, text: string, files = 0): boolean {
  const stages = Array.from({ length: files }, () => "x".repeat(STAGE_CHARS));
  const message: PhoneMessage = { type: "bot_thread", request_id: "x".repeat(40), call: sendCall(box, text, "x".repeat(40), stages) };
  return new TextEncoder().encode(JSON.stringify(message)).length <= MAX_FRAME_BYTES;
}

/**
 * Sends a box's words and the files picked in it (`uploads.ts`), once the computer has every one: to its bot's conversation, into a
 * new thread, or as a reply to its thread (B36, B46). They leave the box at the press and stand in the conversation, or in its waiting
 * line while it answers, until the computer's page shows them (`sentWords.ts`, mission-186); the next message can be written and sent
 * meanwhile, and goes once this one is answered. One not taken comes back to the box with why under it, which stays until the words
 * change. `agent` goes on with another agent where the box's own is blocked (contract, Q-5), which may carry no words of its own: what
 * waits goes with it, and there is nothing to draw, as there is none on a computer whose bots keep a list of posts.
 * Files past what the computer takes at once go right behind as messages of their own, as an agent's do (`sendMessage`).
 * `spoken`: talk mode's turn (`talkBot`), its words alone, marked 🎤 to a computer whose hello says it keeps the mark.
 */
export function sendBot(box: BotBox, written: string, draft?: BotDraft, agent: DeskAgentId | null = null, spoken = false): boolean {
  // The core keeps no blank at the end either, so what is drawn is what its page will hold.
  const text = written.trimEnd();
  const state = usePhone.getState();
  const place = boxKey(box);
  const [part = [], ...more] = spoken || box.kind === "answer" ? [] : messageParts(place);
  const attached = spoken || box.kind === "answer" ? { ids: [], stages: [] } : replyFiles(place) && replyFiles(place, part);
  const says = text.trim() !== "" || (attached?.ids.length ?? 0) > 0;
  if (!attached || (!says && agent === null)) return false;
  // A computer whose bots keep a list of posts takes no other agent for one, and refuses a call that names it (contract B25).
  if (agent !== null && !state.bots?.bots.some((bot) => bot.conversation !== undefined)) return false;
  if (!says || box.kind === "answer" || box.kind === "post") return !state.botSending && press(box, place, place, text, { draft, agent, spoken });
  if (sentFull(state, place)) return false;
  // With no link the words wait on this phone (`later.ts`): not files, nor a change of agent, nor a turn of talk mode.
  if (!state.connected && (spoken || agent !== null || attached.ids.length > 0)) {
    patch({ botRefusal: { box: place, code: "offline" } });
    return false;
  }
  const { thread, row, page } = conversationOf(box);
  // The words of a press that got no answer, back in the box as they were, are that press's still: they go under its request.
  const last = unanswered.get(unansweredKey(place));
  const again = last !== undefined && last.text === text && last.agent === agent && (last.spoken ?? false) === spoken && sameParts(last, draft, attached.ids);
  const say = (request: string, text: string, draft: BotDraft | undefined, agent: DeskAgentId | null, ids: readonly string[], follows = false): number => {
    const id = newSentId();
    const { sent } = usePhone.getState();
    const now: Pick<SentMessage, "state" | "line" | "wrote"> = state.connected ? { state: "waiting", line: willWait(box, sent), wrote: state.inputs } : { state: "later", line: false };
    const message: SentMessage = {
      ...now, id, requestId: request, place, stood: stood(box, draft), shown: false, text, files: spoken ? [] : sendFiles(place, sentBox(id), ids), at: pressedAt(), ...(spoken ? { spoken: true as const } : {}), ...(follows ? { follows: true as const } : {}),
      after: botPlace(page, row?.last_at_unix_ms ?? null), to: { kind: "bot", box, draft, agent, begins: thread === undefined, elsewhere: !spoken && answeredThread(draft?.quote) !== null },
    };
    patch({ sent: withSent(sent, message) });
    return id;
  };
  const id = say(again ? last.requestId : requestId(), text, draft, agent, attached.ids);
  // They go where the first went: the thread a question of it is answered in, and its card is answered once. One that calls other
  // bots makes a thread of its own, which has no number yet, so what is past it stays in the box.
  const follow = draft?.quote ? { text: "", quote: { ...draft.quote, card: undefined } } : undefined;
  for (const ids of draft?.bots?.length ? [] : more) say(requestId(), "", follow, null, ids, true);
  if (!spoken) setBotDraft(place, EMPTIED);
  patch({ botRefusal: state.botRefusal?.box === place ? null : state.botRefusal });
  sendNextToBot(id);
  return true;
}

/** The conversation box `box` writes in, its row as the last frame or its page carried it; none for a new thread's. */
function conversationOf(box: BotBox): { thread: number | undefined; row: PhoneThreadRow | null; page: BotPage | null } {
  const state = usePhone.getState();
  const talk = box.kind === "talk" ? state.bots?.bots.find((one) => one.id === box.bot)?.conversation : null;
  const thread = box.kind === "reply" ? box.thread : talk?.number;
  const page = thread === undefined ? null : (heldPage(thread)?.page ?? null);
  return { thread, page, row: newerRow(talk?.row ?? (thread === undefined ? null : heldRow(state, thread)), page?.page?.row) };
}

/** Whether `message` waits on this phone until the bot's line is empty: it follows another with more files, and the line holds only so many messages. */
function waitsForRoom({ follows, to, id, place }: SentMessage): boolean {
  if (!follows || to.kind !== "bot") return false;
  const { sent } = usePhone.getState();
  const before = sent.slice(0, sent.findIndex((one) => one.id === id));
  const { page } = conversationOf(to.box);
  if (!page?.page) return willWait(to.box, before);
  return page.page.queued.length > 0 || before.some((one) => one.place === place && one.line && one.state === "taken");
}

/** Whether words said in box `box` now wait in the computer's line: while its turn runs or is held up, or others wait before them. */
function willWait(box: BotBox, said: readonly SentMessage[]): boolean {
  const { row, page } = conversationOf(box);
  return row?.state === "working" || row?.state === "thinking" || Boolean(row?.blocked) || (page?.page?.queued.length ?? 0) > 0 || said.some((one) => one.place === boxKey(box) && one.state !== "asks" && !one.shown);
}

type Stood = SentMessage["stood"];
/** The first message of a new thread, or of a conversation not begun: there is no question before it. */
const NOT_BEGUN: Stood = { said: "", asks: "" };
/** Where the conversation stands that words written in `box` now go to, as the screen draws it; for an answer to another thread's question, that question. */
function stood(box: BotBox, draft: BotDraft | undefined): Stood {
  if (answeredThread(draft?.quote) !== null) return draft?.quote?.asks === undefined ? null : { said: "", asks: draft.quote.asks };
  if (box.kind === "start") return NOT_BEGUN;
  const { thread, page } = conversationOf(box);
  if (thread === undefined) return NOT_BEGUN;
  const row = page?.page?.row;
  // Read back from its end, the page holds the newest row over words that end before it; and a copy draws no question that waited.
  if (!page || page.page?.newer || !row?.stand || (page.copy && (row.state === "asking" || pageItems(page).some(waitsForAnswer)))) return null;
  return { said: row.stand, asks: "" };
}

/** The threads past the frame's rows as they were read on this connection, by where they stand: null for one the computer has no more. */
const readStands = new Map<number, string | null>();
/** Those asked for that. */
const readsFor = new Set<number>();
/** The conversation a kept message goes to, as the computer has said it on this connection: undefined until it has. */
function standsNow({ to }: SentMessage): Stood | undefined {
  const { connected, bots, unheard } = usePhone.getState();
  if (to.kind !== "bot" || !connected || !bots || unheard.includes("bots")) return undefined;
  if (answeredThread(to.draft?.quote) !== null) {
    const asks = to.draft?.quote?.asks;
    return [...(bots.asks ?? []), ...(bots.resting ?? [])].some((one) => one.id === asks) ? { said: "", asks: asks! } : null;
  }
  if (to.box.kind === "start") return NOT_BEGUN;
  const { thread } = conversationOf(to.box);
  if (thread === undefined) return NOT_BEGUN;
  const row = bots.bots.find((bot) => bot.conversation?.number === thread)?.conversation?.row ?? bots.rows.find((one) => one.number === thread);
  const stand = row ? (row.stand ?? null) : readStands.get(thread);
  return stand === undefined ? undefined : stand ? { said: stand, asks: "" } : null;
}

/** Words to a bot as `later.ts` asks about and sends them. */
export const botWay: Way = {
  kind: "bot",
  ready: (message) => {
    const now = standsNow(message);
    const { connected, bots, unheard } = usePhone.getState();
    const { to } = message;
    // Past the frame's rows, the thread itself tells, asked once.
    if (now === undefined && connected && bots && !unheard.includes("bots") && to.kind === "bot" && to.box.kind === "reply" && !readsFor.has(to.box.thread) && readThread(to.box.thread)) readsFor.add(to.box.thread);
    return now !== undefined;
  },
  stands: (message) => { const now = standsNow(message); return !!now && now.said === message.stood?.said && now.asks === message.stood.asks; },
  // The core keeps each message's key with it, through a restart too; one that changed the agent is a call of its own, and a computer that names no memory may be from before replies had keys.
  knows: ({ wrote, to }) => to.kind === "bot" && typeof wrote === "string" && usePhone.getState().inputs !== null && to.agent === null,
  ask: ({ id, requestId: key, text, to }) => {
    if (to.kind !== "bot") return false;
    const { box, draft } = to;
    const answers = answeredThread(draft?.quote);
    // One that called other bots began a thread, which its key names.
    const from: BotBox = answers === null ? box : { kind: "reply", thread: answers };
    return call(requestId(), knownCall(from.kind === "talk" && pickedBots(draft?.bots, text).length > 0 ? { kind: "post", bot: from.bot } : from, key), { kind: "has", id, box });
  },
  line: (message) => {
    const { sent } = usePhone.getState();
    return message.to.kind === "bot" && willWait(message.to.box, sent.slice(0, sent.findIndex((one) => one.id === message.id)));
  },
  back: (place, code, which) => wordsBack(place, code, which),
  send: () => sendNextToBot(),
};
/** The computer said its bots anew, or what this phone kept is here: what waited for the link goes on. */
export const resumeBotWords = (): void => resume(botWay);

/** `보내기` and `되돌리기` on a message to a bot that asks (`later.ts`). */
export const sendKeptToBot = (id: number): void => sendAsked(id, botWay);
export const takeKeptFromBot = (id: number): void => takeBackAsked(id, botWay);

/** Sends the oldest message that waits to a bot, once no other send of this phone is on its way. `pressed` is the one pressed just now. */
function sendNextToBot(pressed: number | null = null): void {
  const { botSending, sent } = usePhone.getState();
  const next = nextToGo(sent, "bot", waitsForRoom);
  if (botSending || next?.to.kind !== "bot") {
    if (pressed !== null) tapFelt();
    return;
  }
  const { box, draft, agent } = next.to;
  patch({ sent: changed(sent, next.id, { state: "going" }) });
  if (press(box, next.place, sentBox(next.id), next.text, { draft, agent, spoken: next.spoken === true, sent: next.id, tap: next.id === pressed })) return;
  const code = usePhone.getState().botRefusal?.code ?? "failed";
  if (code !== "offline") return sendEnded(next.id, next.place, code);
  // The link is gone, and the message waits for it (`keepForLater`); a turn of talk mode is told so.
  if (!next.spoken) patch({ botRefusal: null });
  patch({ sent: usePhone.getState().sent.map((one) => (one.id === next.id && one.state === "going" ? { ...one, state: "waiting" } : one)) });
}

/**
 * A send that ended without the core taking it, for `code`: message `id` and those that waited behind it go back to their box
 * (`giveBack`). One the page shows already was taken, whatever its answer said; a send that carried no message, and spoken words,
 * which leave nothing in the box, are said under it alone (`botRefusal`).
 */
function sendEnded(id: number | undefined, box: string, code: string): void {
  const { sent } = usePhone.getState();
  const message = sent.find((one) => one.id === id);
  if (message?.shown) {
    sentFilesTaken(sentBox(message.id));
    patch({ botSending: null, sent: sent.filter((one) => one !== message) });
  } else {
    if (message) wordsBack(message.place, code);
    // In the one change that ends the send, which who waits for it (`talkBot`, `answerBot`) reads how it ended from.
    patch({ botSending: null, ...(!message || message.spoken ? { botRefusal: { box, code } } : {}) });
  }
  sendNextToBot();
}

/**
 * Gives messages of box `box` back to it (`giveBack`). One the core may have, back as it was, alone or with only the files that follow it, is its press's still: sent again
 * it goes under the same request, and one that began a new thread is asked about first (`askReceipt`).
 */
function wordsBack(box: string, code: string | null, which?: (one: SentMessage) => boolean): void {
  const { files, botDrafts: { [box]: since } } = usePhone.getState();
  const back = giveBack(box, code, which);
  const first = back[0];
  if (first?.to.kind !== "bot") return;
  const { text, requestId, to } = first;
  // While an earlier press of the box is still asked about, this one was not sent at all.
  if (unanswered.has(unansweredKey(box)) || (code !== "uncertain" && code !== "in_flight" && !isUnsure(first))) return;
  const alone = back.slice(1).every((one) => one.follows) && !since;
  unanswered.set(unansweredKey(box), { text, agent: to.agent, draft: alone ? usePhone.getState().botDrafts[box] : to.draft, files: files.filter((file) => file.box === sentBox(first.id)).map((file) => file.id), requestId, intent: requestId });
}

/** The core took message `id`, whose record thread `thread` holds where its send made one. */
function messageTaken(id: number, from: BotBox, thread: number | null): void {
  sentFilesTaken(sentBox(id));
  const { sent } = usePhone.getState();
  const message = sent.find((one) => one.id === id);
  if (message?.to.kind !== "bot") return;
  if (from.kind !== "start") {
    const { page } = conversationOf(from);
    const now = message.to.elsewhere ? sent.filter((one) => one.id !== id) : taken(sent, id, message.line);
    // The page may show it already, which only the answer tells for one pressed before anything of it was read.
    return patch({ sent: page ? botShown(now, message.place, page) : now });
  }
  if (thread === null) {
    // The new thread is not known yet: what was written since goes back to its box, which asks for it.
    patch({ sent: sent.filter((one) => one.id !== id) });
    wordsBack(message.place, null);
    return;
  }
  // The thread it made is where it stands from now on, and where those that waited behind it reply.
  const box: BotBox = { kind: "reply", thread };
  const after = { id: -1, line: -1, at: null };
  patch({ sent: taken(sent.map((one) => (one.place !== message.place || one.to.kind !== "bot" ? one : { ...one, place: boxKey(box), after, to: { ...one.to, box, ...(one.id === id ? { start: from.start } : {}) } })), id, false) });
}

/**
 * One press on its way to the core, its files those `filesBox` holds. One send at a time; `sent` is the message it carries
 * (`sentWords.ts`). A new thread whose last press got no answer and was edited since is asked about first (`receipt`): the core may
 * have taken that press, and the edited words would make a second thread.
 */
function press(box: BotBox, key: string, filesBox: string, text: string, { draft, agent, spoken, sent, tap }: { draft: BotDraft | undefined; agent: DeskAgentId | null; spoken: boolean; sent?: number; tap?: boolean }): boolean {
  const state = usePhone.getState();
  const attached = box.kind === "answer" ? { ids: [], stages: [] } : replyFiles(filesBox);
  if (!attached) return false;
  const kept = unansweredKey(key);
  const last = unanswered.get(kept);
  const own = sent === undefined ? undefined : state.sent.find((one) => one.id === sent)?.requestId;
  // The box's own unanswered send is replaced by its new words; another box's never is.
  if (!last && unanswered.size >= UNANSWERED_MAX) {
    patch({ botRefusal: { box: key, code: "unanswered_full" } });
    return false;
  }
  // The files by what was picked, not by their stages: a file uploaded again after a lost connection is the same send's.
  const again = own !== undefined ? last?.requestId === own : last?.text === text && last.agent === agent && (last.spoken ?? false) === spoken && sameParts(last, draft, attached.ids);
  if (last && !again && box.kind === "start") return askReceipt(box, key, kept, last, { text, draft, agent }, sent);
  const id = own ?? (again && last ? last.requestId : requestId());
  // Every message carries a key the core keeps with it, so one that comes twice is one; a card's answer is answered once by its card.
  const intent = box.kind === "answer" ? null : (own ?? (again && last ? last.intent : requestId()));
  const pressed: Unanswered = { text, agent, draft, files: attached.ids, requestId: id, intent, ...(spoken ? { spoken } : {}) };
  // A message holds its own request in the conversation (`sentWords.ts`); what is drawn nowhere is remembered here.
  if (own === undefined) unanswered.set(kept, pressed);
  else unanswered.delete(kept);
  // Talk mode's mark goes only to a computer that keeps it: an older one refuses a send field it does not know.
  // The bots picked with `@` whose name the words still hold go by id, to a computer that takes them (PRD bot-to-bot-talk 3).
  const to = state.botTalks ? pickedBots(pressed.draft?.bots, pressed.text) : [];
  // An answer to another thread's question goes to that thread, from whichever box it was written in.
  const answers = spoken ? null : answeredThread(draft?.quote);
  // Where a thread was answered, to a computer that takes the word: an older one refuses a send field it does not know.
  const main = state.answersFromConversation ? answers !== null || (box.kind === "answer" && box.main === true) : null;
  const send = answering(sendCall(answers === null ? box : { kind: "reply", thread: answers }, text, intent, attached.stages, agent, spoken && state.spokenPosts, to), spoken ? undefined : draft?.quote, main);
  const went = call(id, send, { kind: "send", from: box, box: key, sent: pressed, unanswered: kept }, tap);
  patch(went ? { botSending: { requestId: id, box: key, sent }, botRefusal: null } : { botRefusal: { box: key, code: "offline" } });
  return went;
}

/** The ids of the bots picked into a box whose `@<name>` its words still hold, each once, in the order the words hold them. */
export function pickedBots(picks: readonly BotPick[] | undefined, text: string): string[] {
  // The desktop box's own reading of its chips, longest name first and in the words' order (`outgoing`).
  return outgoing({ text, mentions: [...(picks ?? [])] }).to;
}

/**
 * Talk mode's send from `box` (docs/ui-behavior/voice-input.md, On the phone): one turn's words alone, none of the box's
 * files, quote or words (`only` none, no draft), marked spoken, answered once hided answers it: `taken`, `refused` (said under
 * the box as a typed send's refusal is), or `later` while another send of this phone is still on its way.
 */
export function talkBot(box: BotBox) {
  return (text: string): Promise<"taken" | "refused" | "later"> => {
    if (usePhone.getState().botSending) return Promise.resolve("later");
    if (!sendBot(box, text, undefined, null, true)) return Promise.resolve("refused");
    const id = usePhone.getState().botSending?.requestId;
    if (id === undefined) return Promise.resolve("refused");
    const key = boxKey(box);
    return new Promise((resolve) => {
      const settle = () => {
        const now = usePhone.getState();
        if (now.botSending?.requestId === id) return false;
        resolve(now.botRefusal?.box === key ? "refused" : "taken");
        return true;
      };
      if (settle()) return;
      const stop = usePhone.subscribe(() => {
        if (settle()) stop();
      });
    });
  };
}

/**
 * Asks whether the core took press `sent` of a new thread (`knownCall`): it answers with the thread it made for that intent.
 */
function askReceipt(from: StartBox, box: string, kept: string, sent: Unanswered, then: Pressed | null, message: number | undefined): boolean {
  unanswered.set(kept, sent);
  const id = requestId();
  const asked = call(id, knownCall(from, sent.intent), { kind: "receipt", from, box, sent, unanswered: kept, then });
  patch(asked ? { botSending: { requestId: id, box, sent: message }, botRefusal: null } : { botSending: null, botRefusal: { box, code: "offline" } });
  return asked;
}

/**
 * The core took press `sent` of `box`, which carried `message`; one that carried none (`sendBot`) leaves the box now, and what was
 * written or picked since stays.
 */
function accepted(from: BotBox, box: string, sent: Unanswered, thread: number | null, message: number | undefined): void {
  patch({ botSending: null });
  has(from, box, sent, thread, message);
  sendNextToBot();
}

/** What the core having press `sent` changes on this phone. */
function has(from: BotBox, box: string, sent: Pick<Unanswered, "draft" | "files" | "agent" | "spoken">, thread: number | null, message: number | undefined): void {
  const { files, botDrafts, answeredHere, botTalk } = usePhone.getState();
  const quote = sent.draft?.quote;
  const answers = sent.spoken ? null : answeredThread(quote);
  if (quote && answers !== null) {
    patch({ answeredHere: keepAnswered(answeredHere, { box, thread: answers, text: answeredElsewhere(quote, translate, sent.draft?.text ?? ""), mentions: [], after: botTalk?.page?.items.at(-1)?.id ?? null }) });
  }
  if (message === undefined) {
    const now = botDrafts[box];
    const parts = takenParts(sent, now, files);
    setBotDraft(box, { text: parts.draft ? "" : (now?.text ?? ""), quote: parts.draft || now?.quote === sent.draft?.quote ? undefined : now?.quote, next: parts.draft || now?.next === sent.agent ? undefined : now?.next });
    if (parts.files.length) filesTaken(parts.files);
  } else messageTaken(message, from, thread);
  if (from.kind === "start") threadMade(from, box, thread);
}

/** The new thread of box `box` is `thread`, whose page takes the place of the new one's: what the box holds goes on as a reply to it. */
function threadMade(from: StartBox, box: string, thread: number | null): void {
  if (thread !== null) {
    const to = boxKey({ kind: "reply", thread });
    const left = usePhone.getState().botDrafts[box];
    if (left) {
      setBotDraft(to, joinedDraft(usePhone.getState().botDrafts[to], left));
      setBotDraft(box, EMPTIED);
    }
    moveFiles(box, to);
  }
  startSent(from.bot, from.start.item, thread);
}

const EMPTIED = { text: "", quote: undefined, next: undefined, bots: undefined, unsent: undefined };

/**
 * A new thread not sent yet is cleared (contract B6): its words and files go. A press of it that got no answer stays known, since an
 * emptied box does not say the core never took it: what is written there next asks about it first.
 */
export function clearStart(start: ThreadStart): void {
  const box = startBox(start);
  setBotDraft(box, EMPTIED);
  dropFilesOf(box);
}

/**
 * Answers the bot's question card `ask` of `thread` (B46), as the desktop's card does: true once the core took the answer,
 * false when it refused it or the send could not go, so the card can be answered again; why stays under the thread
 * (`botRefusal`, the card's box). `main`: over the bot's main box, which is told what comes of it.
 */
export function answerBot(thread: number, ask: number, text: string, way: "choice" | "direct", main = false): Promise<boolean> {
  const box: BotBox = { kind: "answer", thread, ask, way, main };
  if (!sendBot(box, text)) return Promise.resolve(false);
  const id = usePhone.getState().botSending?.requestId;
  return new Promise((resolve) => {
    const stop = usePhone.subscribe((state) => {
      if (state.botSending?.requestId === id) return;
      stop();
      resolve(state.botRefusal?.box !== boxKey(box));
    });
  });
}

/** `새 주제로 시작` in bot `bot`'s room (mission-163), to a computer whose hello says `switch`. */
export function startTopic(bot: string): boolean {
  return call(requestId(), { topic: { bot } }, { kind: "topic" });
}

/** `지금 전달` on waiting message `id` of thread `thread`, the desktop's own `deliver` (with-hide/hide issue 4185); refused, it waits as it did. */
export function deliverFromPhone(thread: number, id: number): boolean {
  return call(requestId(), { deliver: { thread, id } }, { kind: "deliver" });
}

/** `다시 시도` on thread `thread`, stopped since `since` (`확인할 것`): the core sends its last message again, once however often it is pressed. */
export function retryFromPhone(thread: number, since: number): Promise<TalkMoreAnswer> {
  return new Promise((settle) => {
    if (!call(requestId(), { retry: { thread, since } }, { kind: "more", settle })) settle({ ok: false, code: "offline" });
  });
}

/** `다른 에이전트로 이어 가기` on thread `thread`, stopped at its agent's limit since `since`: `agent` goes on with the message that turn was cut in, once however often it is pressed. */
export function continueFromPhone(thread: number, since: number, agent: DeskAgentId): Promise<TalkMoreAnswer> {
  return new Promise((settle) => {
    if (!call(requestId(), { send: { thread, text: "", intent: `limit:${since}:${agent}`, continue_with: agent } }, { kind: "more", settle })) settle({ ok: false, code: "offline" });
  });
}

/**
 * `3번 더` on thread `thread`'s question once its talk between bots used its count up (PRD bot-to-bot-talk 4), the
 * desktop's own `talk_more`, to a computer whose hello says `bot_talk`; taken, or why not. The core refuses
 * a second press once the talk has calls again, so a repeat adds nothing.
 */
export function talkMoreFromPhone(thread: number): Promise<TalkMoreAnswer> {
  return new Promise((settle) => {
    if (!call(requestId(), { talk_more: { thread } }, { kind: "more", settle })) settle({ ok: false, code: "offline" });
  });
}

/**
 * ■ on thread `thread`'s turn, the desktop's own `stop`, to a computer whose hello says `bot_stop`. A press while one is on its
 * way is the same stop. What it gives back comes to this phone's box alone (`takeBack`).
 */
export function stopBot(thread: number): void {
  const state = usePhone.getState();
  if (state.botStopping !== null) return;
  const row = heldRow(state, thread) ?? heldPage(thread)?.page.page?.row ?? null;
  const sent = call(requestId(), { stop: { thread } }, { kind: "stop", thread, row });
  patch(sent ? { botStopping: thread, botRefusal: null } : { botRefusal: { box: threadBoxKey(thread), code: "stop_unsent" } });
}

/** The box thread `thread` is written in: its bot's, for a bot's lasting conversation. */
function threadBoxKey(thread: number): string {
  const talk = talkOf(thread);
  return boxKey(talk ? { kind: "talk", bot: talk.bot } : { kind: "reply", thread });
}

/**
 * Puts the message ■ gave back into the box the desktop would (`stoppedBox`), before any words written since, and only then tells the
 * computer so (`stop_taken`), which until then keeps it in the conversation: an answer lost on its way loses nothing. The words are
 * on this phone first (`keepWords`), since its page may be loaded again at any time; where they cannot be, and for a message too long
 * for the phone to send again, nothing is taken and it stays with its end line.
 */
async function takeBack(thread: number, row: PhoneThreadRow | null, { back, item, thread_leaves: leaves = false }: PhoneThreadStopped): Promise<void> {
  if (back === null || item === undefined || (leaves && !row) || !botSendFits({ kind: "reply", thread }, back)) return;
  const own = threadBoxKey(thread);
  const { key: box, start } = stoppedBox(own, leaves, row?.origin, row?.bot ?? "");
  // A send whose answer was lost is this message, or one of the several it is, each on lines of its own (`지금 전달`): taken after
  // all, its key would send no other, and its words still stand in the box.
  const lost = unanswered.get(unansweredKey(box));
  const same = lost !== undefined && lost.files.length === 0 && `\n${back}\n`.includes(`\n${lost.text.trim()}\n`);
  if (same) unanswered.delete(unansweredKey(box));
  const given = (): BotDraft => {
    const drafts = usePhone.getState().botDrafts;
    const there = same && drafts[box] === lost.draft ? undefined : drafts[box];
    const typed = box === own ? undefined : drafts[own];
    const { text, mentions } = withStopped(wordsOf(there), wordsOf(typed), { text: back, mentions: [] });
    return { ...joinedDraft(typed, there), text, bots: mentions.filter((one) => one.kind === "bot") };
  };
  if (!(await keepWords(box, given()))) return;
  const draft = given();
  if (box !== own) {
    setBotDraft(own, EMPTIED);
    moveFiles(own, box);
  }
  setBotDraft(box, draft);
  // What it gave back stands in the box now, not in the conversation.
  patch({ sent: usePhone.getState().sent.filter((one) => one.place !== own || !(one.state === "taken" || (one.wrote !== undefined && (one.state === "later" || one.state === "asks"))) || !`\n${back}\n`.includes(`\n${one.text.trim()}\n`)) });
  call(requestId(), { stop_taken: { thread, item } }, { kind: "stop_taken", thread, left: leaves ? { bot: row!.bot, start } : null });
}

const wordsOf = (draft: BotDraft | undefined): DeskDraft => ({ text: draft?.text ?? "", mentions: [...(draft?.bots ?? [])] });

/**
 * The answer to approval card `id` of thread `thread`, the desktop's own `desk_approval`: one of the agent's options by id, or
 * null for `거절…` on a card with no refusing one, `text` the line written with a refusal. To a computer whose hello says
 * `bot_approval`. A press while one of the same card is on its way sends nothing more; a card another screen answered first is
 * read again, which says how, and any other refusal is said under the conversation as a question's is (`botRefusal`).
 */
export function answerApproval(thread: number, id: number, option: string | null, text?: string): void {
  if ([...waiting.values()].some((one) => one.kind === "approval" && one.thread === thread && one.id === id)) return;
  const sent = call(requestId(), { approval: { thread, id, ...(option === null ? {} : { option }), ...(text ? { text } : {}) } }, { kind: "approval", thread, id });
  patch({ botRefusal: sent ? null : { box: cardBox(thread, id), code: "offline" } });
}

/** The box a card's refusal stands under (`botRefusal`). */
const cardBox = (thread: number, id: number) => boxKey({ kind: "answer", thread, ask: id, way: "choice" });

/**
 * `×`, `모두 치우기`, `다시 보기` or `되돌리기` on threads' question cards `ids` (`desk:<thread>:<item>`), kept in the
 * computer's core: one message for one press, or one for each card to a computer that takes one alone.
 */
export function foldAsks(ids: readonly string[], status: "open" | "dismissed"): void {
  if (ids.length > 1 && usePhone.getState().askFoldsMany) return void sendMessage({ type: "bot_ask_fold", ids, status });
  for (const id of ids) sendMessage({ type: "bot_ask_fold", id, status });
}

/** The thread whose page this phone shows, or none: the computer reads it while it is open. */
export function viewThread(thread: number | null): void {
  sendMessage({ type: "bot_viewing", thread });
}

/**
 * A pick in a box's agent bar, the desktop's own `desk_select`: the bot's next post, or a thread's model, effort or
 * profile. The bar shows the pick once the computer's frame or the thread's page carries it back (mission-135).
 */
export function selectBot(select: BotSelect): void {
  sendMessage({ type: "bot_select", select });
}

/** To a computer that reads no open thread: a thread's replies shown up to item `through`, read here and on the desktop. */
export function seeThread(thread: number, through: number): void {
  sendMessage({ type: "bot_seen", thread, through });
}

/** hided's answer to one call; an answer no call waits for (sent before a reload) is dropped. */
export function onBotThreadResult(frame: Extract<ServerFrame, { type: "bot_thread_result" }>): void {
  const pending = waiting.get(frame.request_id);
  if (!pending) return;
  waiting.delete(frame.request_id);
  const state = usePhone.getState();
  switch (pending.kind) {
    case "has": {
      const message = state.sent.find((one) => one.id === pending.id && one.state === "later");
      const thread = frame.ok ? ((frame.value as { thread?: number | null } | undefined)?.thread ?? null) : null;
      if (thread !== null && message?.to.kind === "bot") has(pending.box, message.place, { ...message.to, files: [] }, thread, pending.id);
      return answered(pending.id, thread !== null ? "taken" : !frame.ok && NEVER_CAME.has(frame.code) ? "never" : "unknown", botWay);
    }
    case "after": {
      const held = heldPage(pending.thread);
      if (!frame.ok || !held?.page.page?.newer) return;
      const { page } = held;
      const shown = pageItems(page);
      if (shown.at(-1)?.id !== pending.cursor) return;
      const next = frame.value as PhoneThreadPage;
      const joined = [...shown, ...next.items];
      const items = keepThreadWindow(joined, true);
      putPage(held.slot, { ...page, page: { ...next, items }, older: [], olderMore: items.length < joined.length || page.olderMore });
      keepStarted(pending.thread, next, null);
      return;
    }
    case "read": {
      const held = heldPage(pending.thread);
      if (frame.ok) keepStarted(pending.thread, frame.value as PhoneThreadPage, pending.rowsRev);
      else if (frame.code === "thread_not_found") dropRow(pending.thread);
      if (held) putPage(held.slot, pending.before !== null ? olderPage(held.page, frame) : newestPage(pending.anew && frame.ok && held.page.page ? { ...held.page, page: { ...held.page.page, newer: false } } : held.page, frame));
      if (pending.before === null && frame.ok) {
        settleThread(pending.thread);
        readStands.set(pending.thread, (frame.value as PhoneThreadPage).row.stand ?? "");
      } else if (frame.code === "thread_not_found") {
        readStands.set(pending.thread, null);
        patch({ sent: usePhone.getState().sent.map((one) => (one.to.kind === "bot" && one.to.box.kind === "reply" && one.to.box.thread === pending.thread && one.state !== "taken" ? { ...one, gone: true as const } : one)) });
      }
      resumeBotWords();
      if (pending.before === null && pending.refresh && (state.threadOpen === pending.thread || held?.slot === "botTalk")) readThread(pending.thread);
      return;
    }
    case "refresh": {
      const older = state.botRoomOlder;
      if (older?.bot !== pending.bot) return;
      if (!frame.ok) return patch({ botRoomOlder: { ...older, refreshFailed: true } });
      const value = frame.value as { rows: PhoneThreadRow[]; more: boolean };
      const changed = new Map(value.rows.map((row) => [row.number, row]));
      const before = value.rows[0]?.number;
      const oldest = older.rows.reduce((least, row) => Math.min(least, row.number), older.cursor ?? NEWEST);
      const more = value.more && before !== undefined && before > oldest;
      const refreshFailed = more && !readRoomChanges(pending, before);
      patch({ botRoomOlder: {
        ...older,
        rows: older.rows.map((row) => changed.get(row.number) ?? row),
        rowsRev: more ? older.rowsRev : pending.rev,
        refreshFailed,
      } });
      return;
    }
    case "find": {
      const find = state.botFind;
      if (find?.thread !== pending.thread || find.section.term !== pending.term) return;
      const { hits, truncated, unavailable } = frame.ok ? (frame.value as FoundItems) : { hits: [], truncated: false, unavailable: "unavailable" as const };
      patch({ botFind: { ...find, hits, press: find.press + 1, section: { ...find.section, index: Math.min(hits.length, 1), total: hits.length, truncated, searching: false, ...(unavailable ? { unavailable_reason: unavailable } : {}) } } });
      return;
    }
    case "threads":
      return pending.settle(frame.ok ? (frame.value as PhoneThreadsPage) : null);
    case "list": {
      const older = state.botRoomOlder;
      if (older?.bot !== pending.bot) return;
      if (!frame.ok) return patch({ botRoomOlder: { ...older, reading: false, failed: true } });
      const value = frame.value as { rows: PhoneThreadRow[]; more: boolean };
      const cursor = value.rows.reduce((oldest, row) => Math.min(oldest, row.number), older.cursor ?? NEWEST);
      const rowsRev = older.rowsRev === null || pending.rowsRev === null
        ? null : Math.min(older.rowsRev, pending.rowsRev);
      patch({ botRoomOlder: { ...older, rows: joinRows(older.rows, value.rows), more: value.more, cursor, reading: false, failed: false, rowsRev } });
      return;
    }
    case "topic":
    case "deliver":
      return;
    case "stop_taken":
      if (!frame.ok || !pending.left) return;
      dropRow(pending.thread);
      return threadLeft(pending.left.bot, pending.thread, pending.left.start?.item ?? null);
    case "stop":
      patch({ botStopping: null });
      if (!frame.ok) return patch({ botRefusal: { box: threadBoxKey(pending.thread), code: frame.code ?? "failed" } });
      void takeBack(pending.thread, pending.row, frame.value as PhoneThreadStopped);
      return;
    case "approval":
      if (!frame.ok && frame.code !== "approval_unknown") return patch({ botRefusal: { box: cardBox(pending.thread, pending.id), code: frame.code ?? "failed" } });
      readThread(pending.thread);
      return;
    case "more":
      return pending.settle(frame.ok ? { ok: true } : { ok: false, code: frame.code ?? "failed" });
    case "send": {
      if (state.botSending?.requestId !== frame.request_id || pending.unanswered !== unansweredKey(pending.box)) return;
      // Taken, or refused for a reason a new press would meet again: the next press is a new send.
      if (frame.ok || (frame.code !== "in_flight" && frame.code !== "uncertain")) unanswered.delete(pending.unanswered);
      const { sent } = state.botSending;
      if (!frame.ok) {
        // The computer no longer holds a file the send named: every file goes up again, and the send waits for them.
        if (sent === undefined && frame.code === "attachment_lost") reuploadFiles(pending.box);
        sendEnded(sent, pending.box, frame.code ?? "failed");
        return;
      }
      const thread = (frame.value as { thread?: number | null } | undefined)?.thread ?? null;
      // A press sent twice under one request is answered without its thread, which its intent names.
      if (pending.from.kind === "start" && thread === null && askReceipt(pending.from, pending.box, pending.unanswered, pending.sent, null, sent)) return;
      return accepted(pending.from, pending.box, pending.sent, thread, sent);
    }
    case "receipt": {
      if (state.botSending?.requestId !== frame.request_id || pending.unanswered !== unansweredKey(pending.box)) return;
      const thread = frame.ok ? ((frame.value as { thread?: number | null } | undefined)?.thread ?? null) : null;
      const { sent } = state.botSending;
      if (thread !== null) {
        unanswered.delete(pending.unanswered);
        if (pending.then === null) return accepted(pending.from, pending.box, pending.sent, thread, sent);
        // The press before made the thread: the words pressed since were written for a new one, so they wait in its box.
        patch({ botSending: null });
        wordsBack(pending.box, null);
        threadMade(pending.from, pending.box, thread);
        return sendNextToBot();
      }
      if (pending.then === null) {
        // The press was taken and its thread is not known yet: what was written since still asks for it.
        accepted(pending.from, pending.box, pending.sent, null, sent);
        if (!usePhone.getState().botDrafts[pending.box] && !usePhone.getState().files.some((file) => file.box === pending.box)) unanswered.delete(pending.unanswered);
        return;
      }
      // Only this refusal says the press was never taken; after any other answer the key and the words wait for the next press.
      if (frame.ok || !NEVER_CAME.has(frame.code)) return sendEnded(sent, pending.box, frame.code ?? "uncertain");
      unanswered.delete(pending.unanswered);
      patch({ botSending: null });
      if (sent === undefined || !press(pending.from, pending.box, sentBox(sent), pending.then.text, { ...pending.then, spoken: false, sent })) sendEnded(sent, pending.box, usePhone.getState().botRefusal?.code ?? "failed");
      return;
    }
  }
}

/** `held` with each row of `rows`, the newer copy of each, oldest first. */
function joinRows(held: readonly PhoneThreadRow[], rows: readonly PhoneThreadRow[]): PhoneThreadRow[] {
  const byNumber = new Map(held.map((row) => [row.number, row]));
  for (const row of rows) if ((byNumber.get(row.number)?.rev ?? -1) < row.rev) byNumber.set(row.number, row);
  return [...byNumber.values()].sort((a, b) => a.number - b.number);
}

/**
 * The threads a conversation's page carries, the ones started from its messages (contract B5), held with the bot's other threads past
 * the frame, so one change of the bot's rows reads them all again. `rowsRev` is what the page was asked at; null leaves the cache's.
 */
function keepStarted(thread: number, page: PhoneThreadPage, rowsRev: number | null): void {
  const talk = talkOf(thread);
  if (!talk || !page.threads?.length) return;
  const held = usePhone.getState().botRoomOlder;
  const kept: BotRoomOlder = held?.bot === talk.bot ? held : { bot: talk.bot, rows: [], more: true, cursor: null, reading: false, failed: false, rowsRev, refreshFailed: false };
  // Rows read at an older revision are read again from it.
  const at = kept.rowsRev !== null && rowsRev !== null ? Math.min(kept.rowsRev, rowsRev) : kept.rowsRev;
  patch({ botRoomOlder: { ...kept, rows: joinRows(kept.rows, page.threads), rowsRev: at } });
}

/** A thread the computer no longer keeps leaves the rows this phone held of it. */
function dropRow(thread: number): void {
  const held = usePhone.getState().botRoomOlder;
  if (held?.rows.some((row) => row.number === thread)) patch({ botRoomOlder: { ...held, rows: held.rows.filter((row) => row.number !== thread) } });
}

function newestPage(page: BotPage, frame: Extract<ServerFrame, { type: "bot_thread_result" }>): BotPage {
  // A page already shown stays, said to be old; with none shown the read failed.
  if (!frame.ok) return frame.code === "thread_not_found" ? { ...page, state: "gone" } : page.page ? { ...page, state: "ok", stale: true } : { ...page, state: "failed" };
  const next = frame.value as PhoneThreadPage;
  if (page.page?.newer) return { ...page, page: { ...next, items: page.page.items, newer: true }, state: "ok", stale: false };
  // The last forward read can hold several pages in page.items. Keep their
  // overlapping prefix on refresh, never join across an unread interval.
  const shown = pageItems(page);
  const at = shown.findIndex((item) => item.id === next.items[0]?.id);
  const over = at > 0 && next.more ? shown.slice(0, at) : [];
  // A copy of a thread that had this number before is none of this one's, nor is what was seen of it.
  const another = page.copy === true && page.page?.row.at_unix_ms !== next.row.at_unix_ms;
  const prefix = another ? [] : page.copy ? settledPrefix(over) : over;
  const joined = [...prefix, ...next.items];
  const held = keepThreadWindow(joined, true);
  const older = held.slice(0, Math.max(0, held.length - next.items.length));
  return { ...page, page: next, copy: undefined, ...(another ? { seen: undefined, fresh: undefined } : {}), state: "ok", stale: false, older, olderMore: held.length < joined.length || prefix.length < over.length || (older.length ? page.olderMore : next.more) };
}

function olderPage(page: BotPage, frame: Extract<ServerFrame, { type: "bot_thread_result" }>): BotPage {
  if (!frame.ok) return { ...page, olderReading: false, olderFailed: true };
  const value = frame.value as PhoneThreadPage;
  const known = new Set([...page.older, ...(page.page?.items ?? [])].map((item) => item.id));
  const items: PhoneItem[] = value.items.filter((item) => !known.has(item.id));
  const joined = [...items, ...pageItems(page)];
  const kept = keepThreadWindow(joined, false);
  if (page.page && (kept.length < joined.length || page.page.newer)) {
    return { ...page, page: { ...page.page, items: kept, newer: true }, older: [], olderMore: value.more, olderReading: false, olderFailed: false };
  }
  return { ...page, older: [...items, ...page.older], olderMore: value.more, olderReading: false, olderFailed: false };
}

/** Moves on with each connection lost: the one after may reach a computer that started again and counts its threads' changes anew. */
let connection = 0;
export const botConnection = (): number => connection;

/** The socket closed: no answer comes for a call still waiting; a message on its way waits for the link (`later.ts`), and any other send is said to be unsent. */
export function refuseWaitingBotCalls(): void {
  connection += 1;
  for (const pending of waiting.values()) {
    if (pending.kind === "threads") pending.settle(null);
    else if (pending.kind === "more") pending.settle({ ok: false, code: "offline" });
  }
  const card = [...waiting.values()].find((one) => one.kind === "approval");
  waiting.clear();
  readStands.clear();
  readsFor.clear();
  const { sent, botSending } = usePhone.getState();
  keepForLater("bot");
  // A message waits for the link where it stands, and one the page shows was taken.
  const said = sent.some((one) => one.id === botSending?.sent && (one.shown || !one.spoken));
  const state = usePhone.getState();
  const still = (page: BotPage | null) => (page?.olderReading ? { ...page, olderReading: false } : page);
  patch({
    botSending: null,
    // A search its answer never came for is asked again by the next press.
    ...(state.botFind?.section.searching ? { botFind: null } : {}),
    botStopping: null,
    botRefusal: state.botSending && !said ? { box: state.botSending.box, code: "offline" } : card ? { box: cardBox(card.thread, card.id), code: "offline" } : state.botRefusal,
    botPage: still(state.botPage),
    botTalk: still(state.botTalk),
    botRoomOlder: state.botRoomOlder ? { ...state.botRoomOlder, reading: false, rowsRev: null, refreshFailed: false } : null,
  });
}

/** The page's items oldest first: those read before it, then its own. */
export function pageItems(page: BotPage): PhoneItem[] {
  return [...page.older, ...(page.page?.items ?? [])];
}
