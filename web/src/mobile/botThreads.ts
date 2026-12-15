// Hide Bot's threads on the phone (PRD Hide Bot 2 B36, B37, B46): one
// `bot_thread` per call, answered by one `bot_thread_result` to this phone
// alone, as the desktop window's `desk_thread_call` is. A thread's page is
// read when it opens and again when its row's `rev` moves; older items and a
// bot's older threads are read on a press. A send leaves its box's words in
// the box until the core took them; one whose answer never came goes again
// under the same request id, and a new post under the same intent, so the
// core takes it once.

import { sameParts, takenParts, type SentParts } from "../sentParts";
import { keepThreadWindow } from "../threadHistory";
import type { BotSelect, BotThreadCall, PhoneItem, PhoneMessage, PhoneThreadPage, PhoneThreadRow, ServerFrame } from "./protocol";
import { MAX_FRAME_BYTES, STAGE_CHARS } from "./protocol";
import { patch, usePhone, type BotPage, type BotRoomOlder } from "./store";
import { filesTaken, replyFiles, reuploadFiles } from "./uploads";

type Send = (message: PhoneMessage) => boolean;

let sendMessage: Send = () => false;
let requestId: () => string = () => crypto.randomUUID();

/** Where messages go and how a request is named, set once by the connection (as `bindUploads`). */
export function bindBotThreads(send: Send, newRequestId: () => string): void {
  sendMessage = send;
  requestId = newRequestId;
}

/** The box a send leaves from: a bot's new post, a thread's reply, or a card's answer. */
export type BotBox = { kind: "post"; bot: string } | { kind: "reply"; thread: number } | { kind: "answer"; thread: number; ask: number; way: "choice" | "direct" };

export function boxKey(box: BotBox): string {
  switch (box.kind) {
    case "post":
      return `bot:${box.bot}`;
    case "reply":
      return `thread:${box.thread}`;
    case "answer":
      return `ask:${box.thread}:${box.ask}`;
  }
}

type Waiting =
  | { kind: "after"; thread: number; cursor: number }
  | { kind: "read"; thread: number; before: number | null; refresh: boolean }
  | { kind: "list"; bot: string; rowsRev: number | null }
  | RoomRefresh
  | { kind: "send"; box: string; sent: Unanswered; unanswered: string };

/** One scan of the changed rows, sharing the ordinary list's page and byte limits. */
type RoomRefresh = { kind: "refresh"; bot: string; since: number | null; rev: number };

/** The calls sent that hided has not answered, by request id; a lost connection answers none of them. */
const waiting = new Map<string, Waiting>();

/** A send no answer settled: a press again on the same words and files in its box goes under the same id and intent. */
type Unanswered = SentParts<{ text: string } | undefined> & { text: string; requestId: string; intent: string | null };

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

function unansweredKey(box: string): string {
  return `${usePhone.getState().room ?? ""}|${box}`;
}


function call(id: string, message: BotThreadCall, what: Waiting): boolean {
  if (!sendMessage({ type: "bot_thread", request_id: id, call: message })) return false;
  waiting.set(id, what);
  return true;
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
  const page = usePhone.getState().botPage;
  if (before !== null && page?.thread === thread) patch({ botPage: { ...page, olderReading: true, olderFailed: false } });
  return call(requestId(), { read: before === null ? { thread } : { thread, before } }, { kind: "read", thread, before, refresh: false });
}

/**
 * The open thread's page: read when the thread opens, and again once its row's `rev` moved past the page's or a read failed;
 * a page that is current is kept.
 */
export function openThreadPage(thread: number, rev: number | null, refresh = false): void {
  const page = usePhone.getState().botPage;
  if (page?.thread !== thread) patch({ botPage: { thread, page: null, state: "reading", stale: false, older: [], olderMore: null, olderReading: false, olderFailed: false } });
  else if (!refresh && page.page && page.state === "ok" && !page.stale && page.page.row.rev === rev) return;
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

/** Only list replies update the room's cached rows, independently of the thread page. */
export function refreshRoomRows(bot: string, rev: number): void {
  const older = usePhone.getState().botRoomOlder;
  if (older?.bot !== bot || older.cursor === null || older.reading || older.rowsRev === rev) return;
  if ([...waiting.values()].some((pending) => pending.kind === "refresh" && pending.bot === bot)) return;
  const before = older.rows.reduce((newest, row) => Math.max(newest, row.number + 1), 0);
  // When the core's revisions start over, read the whole visible range once.
  const since = older.rowsRev !== null && older.rowsRev < rev ? older.rowsRev : null;
  const refreshFailed = !readRoomChanges({ kind: "refresh", bot, since, rev }, before);
  if (refreshFailed !== older.refreshFailed) patch({ botRoomOlder: { ...older, refreshFailed } });
}

/** The message a send makes, with the stages of the box's files; `fits` says whether it is one phone message hided reads. */
function sendCall(box: BotBox, text: string, intent: string | null, stages: readonly string[]): BotThreadCall {
  const files = stages.length > 0 ? { stages: [...stages] } : {};
  switch (box.kind) {
    case "post":
      return { send: { bot: box.bot, text, ...(intent ? { intent } : {}), ...files } };
    case "reply":
      return { send: { thread: box.thread, text, ...files } };
    case "answer":
      return { send: { thread: box.thread, text, ask: box.ask, way: box.way } };
  }
}

/** Whether `text` from `box`, with `files` files, fits one message hided reads (`MAX_FRAME_BYTES`). */
export function botSendFits(box: BotBox, text: string, files = 0): boolean {
  const stages = Array.from({ length: files }, () => "x".repeat(STAGE_CHARS));
  const message: PhoneMessage = { type: "bot_thread", request_id: "x".repeat(40), call: sendCall(box, text, "x".repeat(40), stages) };
  return new TextEncoder().encode(JSON.stringify(message)).length <= MAX_FRAME_BYTES;
}

/**
 * Sends a box's words and the files picked in it (`uploads.ts`), once the computer has every one: a new post to its bot, a reply to
 * its thread, or a card's answer (B36, B46). One send at a time; the words and files stay in their box until the core took them,
 * and a refusal stays under the box until the words change.
 */
export function sendBot(box: BotBox, text: string, draft?: { text: string }): boolean {
  const state = usePhone.getState();
  const key = boxKey(box);
  const own = box.kind !== "answer" && state.filesFor === key && state.files.length > 0;
  const attached = own ? replyFiles() : { ids: [], stages: [] };
  if (state.botSending || !attached || (!text.trim() && attached.ids.length === 0)) return false;
  const kept = unansweredKey(key);
  const last = unanswered.get(kept);
  // The box's own unanswered send is replaced by its new words; another box's never is.
  if (!last && unanswered.size >= UNANSWERED_MAX) {
    patch({ botRefusal: { box: key, code: "unanswered_full" } });
    return false;
  }
  // The files by what was picked, not by their stages: a file uploaded again after a lost connection is the same send's.
  const again = last?.text === text && sameParts(last, draft, attached.ids) ? last : null;
  const id = again?.requestId ?? requestId();
  const intent = box.kind === "post" ? (again?.intent ?? requestId()) : null;
  const press = again ?? { text, draft, files: attached.ids, requestId: id, intent };
  unanswered.set(kept, press);
  const sent = call(id, sendCall(box, text, intent, attached.stages), { kind: "send", box: key, sent: press, unanswered: kept });
  patch(sent ? { botSending: { requestId: id, box: key }, botRefusal: null } : { botRefusal: { box: key, code: "offline" } });
  return sent;
}

/**
 * Answers the bot's question card `ask` of `thread` (B46), as the desktop's card does: true once the core took the answer,
 * false when it refused it or the send could not go, so the card can be answered again; why stays under the thread
 * (`botRefusal`, the card's box).
 */
export function answerBot(thread: number, ask: number, text: string, way: "choice" | "direct"): Promise<boolean> {
  const box: BotBox = { kind: "answer", thread, ask, way };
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
    case "after": {
      const page = state.botPage;
      if (!frame.ok || page?.thread !== pending.thread || !page.page?.newer) return;
      const shown = pageItems(page);
      if (shown.at(-1)?.id !== pending.cursor) return;
      const next = frame.value as PhoneThreadPage;
      const joined = [...shown, ...next.items];
      const items = keepThreadWindow(joined, true);
      patch({ botPage: { ...page, page: { ...next, items }, older: [], olderMore: items.length < joined.length || page.olderMore } });
      return;
    }
    case "read": {
      const page = state.botPage;
      if (pending.before !== null) {
        if (page?.thread === pending.thread) patch({ botPage: olderPage(page, frame) });
        return;
      }
      if (page?.thread === pending.thread) patch({ botPage: newestPage(page, frame) });
      if (pending.refresh && state.threadOpen === pending.thread) readThread(pending.thread);
      return;
    }
    case "refresh": {
      const older = state.botRoomOlder;
      if (older?.bot !== pending.bot) return;
      if (!frame.ok) return patch({ botRoomOlder: { ...older, refreshFailed: true } });
      const value = frame.value as { rows: PhoneThreadRow[]; more: boolean };
      const changed = new Map(value.rows.map((row) => [row.number, row]));
      const before = value.rows[0]?.number;
      const more = value.more && before !== undefined && older.cursor !== null && before > older.cursor;
      const refreshFailed = more && !readRoomChanges(pending, before);
      patch({ botRoomOlder: {
        ...older,
        rows: older.rows.map((row) => changed.get(row.number) ?? row),
        rowsRev: more ? older.rowsRev : pending.rev,
        refreshFailed,
      } });
      return;
    }
    case "list": {
      const older = state.botRoomOlder;
      if (older?.bot !== pending.bot) return;
      if (!frame.ok) return patch({ botRoomOlder: { ...older, reading: false, failed: true } });
      const value = frame.value as { rows: PhoneThreadRow[]; more: boolean };
      const known = new Set(older.rows.map((row) => row.number));
      const cursor = value.rows.reduce((oldest, row) => Math.min(oldest, row.number), older.cursor ?? NEWEST);
      const added = value.rows.filter((row) => !known.has(row.number));
      const rowsRev = older.rowsRev === null || pending.rowsRev === null
        ? null : Math.min(older.rowsRev, pending.rowsRev);
      patch({ botRoomOlder: { ...older, rows: [...added, ...older.rows], more: value.more, cursor, reading: false, failed: false, rowsRev } });
      return;
    }
    case "send": {
      if (state.botSending?.requestId !== frame.request_id || pending.unanswered !== unansweredKey(pending.box)) return;
      // Taken, or refused for a reason a new press would meet again: the next press is a new send.
      if (frame.ok || (frame.code !== "in_flight" && frame.code !== "uncertain")) unanswered.delete(pending.unanswered);
      const drafts = { ...state.botDrafts };
      // Words written while the send was on its way stay in the box.
      const taken = takenParts(pending.sent, drafts[pending.box], state.files);
      if (frame.ok && taken.draft) delete drafts[pending.box];
      patch({ botSending: null, botDrafts: drafts, botRefusal: frame.ok ? null : { box: pending.box, code: frame.code ?? "failed" } });
      if (frame.ok && taken.files.length) filesTaken(taken.files);
      // The computer no longer holds a file the send named: every file goes up again, and the send waits for them.
      else if (frame.code === "attachment_lost") reuploadFiles();
      return;
    }
  }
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
  const prefix = at > 0 && next.more ? shown.slice(0, at) : [];
  const joined = [...prefix, ...next.items];
  const held = keepThreadWindow(joined, true);
  const older = held.slice(0, Math.max(0, held.length - next.items.length));
  return { ...page, page: next, state: "ok", stale: false, older, olderMore: held.length < joined.length || (older.length ? page.olderMore : next.more) };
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

/** The socket closed: no answer comes for a call still waiting, and a send on its way is said to be unsent. */
export function refuseWaitingBotCalls(): void {
  waiting.clear();
  const state = usePhone.getState();
  const page = state.botPage;
  patch({
    botSending: null,
    botRefusal: state.botSending ? { box: state.botSending.box, code: "offline" } : state.botRefusal,
    botPage: page?.olderReading ? { ...page, olderReading: false } : page,
    botRoomOlder: state.botRoomOlder ? { ...state.botRoomOlder, reading: false, rowsRev: null, refreshFailed: false } : null,
  });
}

/** The page's items oldest first: those read before it, then its own. */
export function pageItems(page: BotPage): PhoneItem[] {
  return [...page.older, ...(page.page?.items ?? [])];
}
