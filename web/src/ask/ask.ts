// The small window's rules (Ask with a hotkey, mission-156, E1 and E2), over
// what the host hands it (`web/src/hostAsk.ts`): which key does what, what
// the chip says, and what one send carries to the bot's hotkey
// conversation. The page (`AskApp.tsx`) draws them.

import { askBundleText, shownAppName, type AskActivity, type AskBundle, type AskPicked } from "../hostAsk";
import type { AttachmentInput } from "../attachments";
import type { DeskThreadCall } from "../deskThreadCall";
import type { DeskAgentId, DeskItem, DeskThreadAsk, DeskThreadRow } from "../snapshot";
import type { TFunction } from "i18next";
import { composingKey } from "../keys";

/** What a key in the box does beside Enter, which the box sends itself: ⌘Enter (Ctrl+Enter off macOS) sends and opens Hide, ⌘N (Ctrl+N) starts a new conversation, ⌘W (Ctrl+W) folds the window, Esc closes it. */
export type AskKey = "open" | "new" | "close" | "fold";

/** The key's meaning in the small window, or null for one the box keeps; a key that ends an input method's composition is never one. */
export function askKey(event: { key: string; code?: string; metaKey: boolean; ctrlKey: boolean; shiftKey: boolean; altKey: boolean; isComposing: boolean; keyCode: number }, platform: string): AskKey | null {
  if (composingKey(event)) return null;
  if (event.key === "Escape" && !event.metaKey && !event.ctrlKey && !event.altKey && !event.shiftKey) return "close";
  const mod = platform === "darwin" ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
  if (event.key === "Enter" && mod && !event.altKey && !event.shiftKey) return "open";
  if (event.key.toLowerCase() === "n" && mod && !event.altKey && !event.shiftKey) return "new";
  // ⌘W (Ctrl+W), with ⇧ too, by the key's place whatever the layout: the window's ordinary close, which folds it as the
  // chord does (operator, 2026-12-18), where no menu's close took the key first.
  if (event.code === "KeyW" && mod && !event.altKey) return "fold";
  return null;
}

/** How long after it last moved a press still continues a Hide & Peek conversation (Doop `Hide & Peek 작은 창 · 이어지는 흐름`, ① and ②). */
export const ASK_CONTINUE_MS = 30 * 60_000;

/**
 * The Hide & Peek conversation the small window shows: one of its bot's, or a new one (`thread` null) not sent to yet,
 * with the one before it offered to go back to (`이어가기`): one older than a press continues (`just` false), or the one
 * the window showed when `+` started a new one (`just`).
 */
export type AskTalk = { thread: number | null; previous: { thread: number; just: boolean } | null };

/**
 * The conversation a press opens (operator decision 2026-12-17): the bot's Hide & Peek conversation that moved last when
 * it moved within [`ASK_CONTINUE_MS`], else a new one, with that one to go back to.
 */
export function pressTalk(rows: readonly Pick<DeskThreadRow, "number" | "last_at_unix_ms">[], now: number): AskTalk {
  const last = rows.reduce<(typeof rows)[number] | null>((newest, row) => (newest === null || row.last_at_unix_ms > newest.last_at_unix_ms ? row : newest), null);
  if (last === null) return { thread: null, previous: null };
  return now - last.last_at_unix_ms < ASK_CONTINUE_MS ? { thread: last.number, previous: null } : { thread: null, previous: { thread: last.number, just: false } };
}

/** What a Hide & Peek conversation was about, its first message's picture's name (`<앱> · 고른 영역`), when it had one. */
export function talkAbout(row: Pick<DeskThreadRow, "attachments">): string | null {
  const name = row.attachments[0]?.name;
  return name ? pickedWords(name) : null;
}

/** A pick's picture name as the chip's words it was made from (`fileName`): its name without the picture's extension. */
export function pickedWords(name: string): string {
  return name.endsWith(PICTURE_EXTENSION) ? name.slice(0, -PICTURE_EXTENSION.length) : name;
}

/** The modifier ⌘Enter is written with on this system: ⌘ on macOS, Ctrl on Windows and Linux. */
export function modKey(platform: string): string {
  return platform === "darwin" ? "⌘" : "Ctrl";
}

/**
 * The chip's words (Doop ②): `<app> · 앱 전체` or `<app> · 고른 영역`, then what was read of it, or
 * that nothing was; and why, for the line under the words, with what the operator can do about it (`next`): macOS's
 * settings when Accessibility is missing, or dragging an area of an app that gave nothing.
 */
export function targetWords(update: AskPicked, t: TFunction<"translation">): { name: string; detail: string; failed?: true; reason?: string; next?: "settings" | "drag" } {
  let name: string;
  if (update.target.app === "") {
    name = t("ask.target.area");
  } else {
    name = t(update.target.kind === "region" ? "ask.target.region" : "ask.target.window", { app: shownAppName(update.target.app) });
  }
  if (update.state === "reading") return { name, detail: t("ask.target.reading") };
  if (update.state === "failed" || !update.bundle) {
    if (update.failure === "permission") return { name, detail: t("ask.target.failed"), failed: true, reason: t("ask.target.permission"), next: "settings" };
    return { name, detail: t("ask.target.failed"), failed: true, reason: t("ask.target.noText"), next: "drag" };
  }
  // The text could not be read: the picture stands for the window, and with none either nothing was read (review S8).
  if (update.bundle.completeness.text === "unavailable") return update.bundle.image ? { name, detail: t("ask.target.pictureOnly") } : { name, detail: t("ask.target.failed"), failed: true };
  const count = update.bundle.pieces.filter((piece) => piece.text.trim() !== "").length;
  // The picture itself says there is one.
  return { name, detail: t("ask.target.read", { count }) };
}

/**
 * Where the conversation's last exchange starts, which the small window draws on from (Doop `Hide & Peek 최종 UI`, 02 ①):
 * the operator's message the bot's last answer came to, else the thread's first message (`head`) when it was that one;
 * with no answer yet, the operator's newest message. An item's id names it and never orders it (`next_id` in
 * `hide-core/src/desk.rs`), so every place is read from the page.
 */
export function lastExchangeStart(items: readonly DeskItem[], head: number | null): number | null {
  const answer = items.findLastIndex((item) => item.kind === "reply");
  if (answer < 0) return items.findLast((item) => item.kind === "user")?.id ?? head;
  return items.slice(0, answer).findLast((item) => item.kind === "user")?.id ?? head ?? items[answer]!.id;
}

/**
 * The conversation from item `start` on, by its place: the page's items, with the thread's first message before them
 * (`head`) when it starts there. A page without that item was either read before the item was made, and then null, or the
 * item has left it by its front, and then all of the page: an id made later tells the second, since ids are given in the
 * order items are made.
 */
export function talkFrom(items: readonly DeskItem[], head: number | null, start: number): { head: boolean; items: readonly DeskItem[] } | null {
  if (start === head) return { head: true, items };
  let at = items.findIndex((item) => item.id === start);
  // The line that says the conversation moved to another agent from this message stands just before it: it goes too.
  while (at > 0 && items[at - 1]!.kind === "profile" && (items[at - 1] as { agent?: string }).agent) at -= 1;
  if (at >= 0) return { head: false, items: items.slice(at) };
  return items.some((item) => item.id > start) ? { head: false, items } : null;
}

/** The bytes a staged file's name may take, extension included (`safeName` in `../attachments.ts`, the daemon's cap). */
const FILE_NAME_BYTES = 96;
const PICTURE_EXTENSION = ".jpg";

/**
 * The picture's file name: the chip's words with no character a path or a prompt would misread, cut whole characters
 * at a time so the name with its extension stays within the daemon's byte cap (a Korean character is three bytes).
 */
function fileName(words: string): string {
  const flat = [...words].map((char) => (char.charCodeAt(0) < 0x20 || '"\\/:*?<>|'.includes(char) ? " " : char)).join("").replace(/\s+/g, " ").trim() || "screen";
  const encoder = new TextEncoder();
  let stem = "";
  for (const char of flat) {
    if (encoder.encode(stem + char + PICTURE_EXTENSION).length > FILE_NAME_BYTES) break;
    stem += char;
  }
  return `${stem.trim()}${PICTURE_EXTENSION}`;
}

/** The picture the bundle carries, as the file the post keeps with the conversation (E2: the original stays as an attachment). */
export function bundleFiles(bundle: AskBundle, name: string): AttachmentInput[] {
  if (!bundle.image) return [];
  const raw = atob(bundle.image.data);
  const bytes = new Uint8Array(raw.length);
  for (let at = 0; at < raw.length; at += 1) bytes[at] = raw.charCodeAt(at);
  return [{ name: fileName(name), bytes }];
}

/**
 * The one send to one of bot `bot`'s Hide & Peek conversations, `thread`, or to a new one (E2): the words as written, the bundle's picture among `stages` and
 * its lines as what the agent alone reads, with the window it was asked over, which `hide app` acts on by default for
 * that conversation (round 2, A2; a region over no window names none), or none of them when the chip was taken off or nothing was read; `open` brings
 * Hide's windows forward on the conversation once it is taken (⌘Enter).
 */
export function askCall({ bot, thread = null, text, bundle, stages, kept = [], intent, open, pick = null, spoken = false }: { bot: string; /** The conversation it continues; none starts a new one. */ thread?: number | null; text: string; bundle: AskBundle | null; stages: string[]; /** Files Hide holds for the box since ■ gave them back. */ kept?: string[]; intent: string; open: boolean; /** The agent the small window's bar chose, which the message runs on; none leaves it on the conversation's own. */ pick?: AskPick | null; /** Talk mode's turn, to a core that keeps the mark (`desk.spoken_posts`). */ spoken?: boolean }): Extract<DeskThreadCall, { send: unknown }> {
  return {
    send: {
      bot,
      ...(thread === null ? { new_conversation: true } : { thread }),
      text,
      mentions: [],
      source: "hotkey",
      intent,
      ...(stages.length > 0 ? { stages } : {}),
      ...(kept.length > 0 ? { kept } : {}),
      ...(bundle ? { context: askBundleText(bundle) } : {}),
      ...(bundle && bundle.window.id !== "" ? { picked: { app: bundle.app.name, pid: bundle.app.pid, window_id: bundle.window.id, title: bundle.window.title } } : {}),
      ...(pick ? { pick } : {}),
      ...(open ? { open: true } : {}),
      ...(spoken ? { spoken: true } : {}),
    },
  };
}

/** An agent, profile, model and effort the small window's bar chose for the hotkey conversation (`DeskThreadSend::pick`). */
export type AskPick = { agent: DeskAgentId | null; model: string | null; effort: string | null; profile?: string | null };

/**
 * What the hotkey conversation does now, for the host, whose desk Hide shows it by its pose
 * (`AskActivity`): it works while a turn runs or waits for its seat, it asks with a card of its own (a step hard to undo,
 * the screen, its agent's question), the newest of them, and it holds an answer not read yet (the core's read axis,
 * `DeskThreadRow.unread`); a reply only read as a question, a session's or a mission's ask brings nothing back, since the
 * conversation itself waits on none of them.
 */
export function hotkeyActivity(row: Pick<DeskThreadRow, "number" | "state" | "blocked" | "unread"> | null, live: boolean, asks: readonly Pick<DeskThreadAsk, "id" | "thread" | "ask" | "since_unix_ms">[]): Omit<AskActivity, "doing" | "thread" | "about" | "talking"> {
  if (row === null) return { working: false, asking: null, unread: false };
  const working = live || row.state === "thinking" || row.state === "working" || (row.state === "waiting" && row.blocked === null);
  const own = asks.filter((one) => one.thread === row.number && (one.ask.kind === "approval" || one.ask.kind === "bot"));
  const newest = own.reduce<(typeof own)[number] | null>((last, one) => (last === null || one.since_unix_ms > last.since_unix_ms ? one : last), null);
  return { working, asking: newest?.id ?? null, unread: row.unread };
}
