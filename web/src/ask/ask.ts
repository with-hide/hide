// The small window's rules (Ask with a hotkey, mission-156, E1 and E2), over
// what the host hands it (`web/src/hostAsk.ts`): which key does what, what
// the chip says, and what one send carries to the bot's hotkey
// conversation. The page (`AskApp.tsx`) draws them.

import { askBundleText, askElementLabel, shownAppName, type AskActivity, type AskBundle, type AskPicked } from "../hostAsk";
import type { AttachmentInput } from "../attachments";
import type { DeskThreadCall } from "../deskThreadCall";
import type { DeskAgentId, DeskItem, DeskThreadAsk, DeskThreadRow } from "../snapshot";
import type { TFunction } from "i18next";
import { composingKey } from "../keys";

/** What a key in the box does beside Enter, which the box sends itself: ⌘Enter (Ctrl+Enter off macOS) sends and opens Hide, Esc hides the window. */
export type AskKey = "open" | "hide";

/** The key's meaning in the small window, or null for one the box keeps; a key that ends an input method's composition is never one. */
export function askKey(event: { key: string; metaKey: boolean; ctrlKey: boolean; shiftKey: boolean; altKey: boolean; isComposing: boolean; keyCode: number }, platform: string): AskKey | null {
  if (composingKey(event)) return null;
  if (event.key === "Escape" && !event.metaKey && !event.ctrlKey && !event.altKey && !event.shiftKey) return "hide";
  const mod = platform === "darwin" ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
  if (event.key === "Enter" && mod && !event.altKey && !event.shiftKey) return "open";
  return null;
}

/** The modifier ⌘Enter is written with on this system: ⌘ on macOS, Ctrl on Windows and Linux. */
export function modKey(platform: string): string {
  return platform === "darwin" ? "⌘" : "Ctrl";
}

const CHIP_SNIPPET_CHARS = 28;
const clipSnippet = (text: string): string => {
  const flat = text.replace(/\s+/g, " ").trim();
  return flat.length <= CHIP_SNIPPET_CHARS ? flat : `${flat.slice(0, CHIP_SNIPPET_CHARS - 1)}…`;
};

/**
 * The chip's words (Doop ②): `<app> · 창 전체`, `<app> · 고른 영역`, or `<app> · <요소>` (I4), then what was read of it, or
 * that nothing was; and why, for the line under the words, with what the operator can do about it (`next`): macOS's
 * settings when Accessibility is missing, or dragging an area of an app that gave nothing.
 */
export function targetWords(update: AskPicked, t: TFunction<"translation">): { name: string; detail: string; failed?: true; reason?: string; next?: "settings" | "drag" } {
  let name: string;
  if (update.target.app === "") {
    name = t("ask.target.area");
  } else if (update.target.kind === "element" && update.target.element) {
    name = t("ask.target.element", { app: shownAppName(update.target.app), element: askElementLabel(update.target.element, t) });
  } else {
    name = t(update.target.kind === "region" ? "ask.target.region" : "ask.target.window", { app: shownAppName(update.target.app) });
  }
  if (update.state === "reading") return { name, detail: t("ask.target.reading") };
  if (update.state === "failed" || !update.bundle) {
    if (update.failure === "permission") return { name, detail: t("ask.target.failed"), failed: true, reason: t("ask.target.permission"), next: "settings" };
    // The element pointed at left the window's list before it was picked: the chip asks to pick again.
    if (update.failure === "gone") return { name, detail: t("ask.target.gone"), failed: true };
    return { name, detail: t("ask.target.failed"), failed: true, reason: t("ask.target.noText"), next: "drag" };
  }
  // The text could not be read: the picture stands for the window, and with none either nothing was read (review S8).
  if (update.bundle.completeness.text === "unavailable") return update.bundle.image ? { name, detail: t("ask.target.pictureOnly") } : { name, detail: t("ask.target.failed"), failed: true };
  if (update.target.kind === "element") {
    const snippet = clipSnippet(update.target.element?.snippet || update.bundle.picked?.text || update.bundle.picked?.name || "");
    if (snippet) return { name, detail: t("ask.target.elementQuote", { text: snippet }) };
  }
  const count = update.bundle.pieces.filter((piece) => piece.text.trim() !== "").length;
  // The picture itself says there is one.
  return { name, detail: t("ask.target.read", { count }) };
}

/**
 * Where the bot's last answer starts in a conversation, as the item that comes first: the answer itself, or a card it asked
 * with, which stands before it in the page and is drawn inside it. With no answer yet it is the operator's newest message,
 * the thread's first (`head`) when it is the only one. An item's id names it and never orders it (`next_id` in
 * `hide-core/src/desk.rs`), so every place is read from the page.
 */
export function lastAnswerStart(items: readonly DeskItem[], head: number | null): number | null {
  const answer = items.findLastIndex((item) => item.kind === "reply");
  if (answer < 0) return items.findLast((item) => item.kind === "user")?.id ?? head;
  const reply = items[answer] as Extract<DeskItem, { kind: "reply" }>;
  const held = new Set((reply.lines ?? []).flatMap((line) => (line.kind === "item" ? [line.id] : [])));
  return (items.find((item, index) => index < answer && held.has(item.id)) ?? reply).id;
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
 * The one send to bot `bot`'s hotkey conversation (E2): the words as written, the bundle's picture among `stages` and
 * its lines as what the agent alone reads, with the window it was asked over, which `hide app` acts on by default for
 * that conversation (round 2, A2; a region over no window names none), or none of them when the chip was taken off or nothing was read; `open` brings
 * Hide's windows forward on the conversation once it is taken (⌘Enter).
 */
export function askCall({ bot, text, bundle, stages, intent, open, pick = null }: { bot: string; text: string; bundle: AskBundle | null; stages: string[]; intent: string; open: boolean; /** The agent the small window's bar chose, which the message runs on; none leaves it on the conversation's own. */ pick?: AskPick | null }): Extract<DeskThreadCall, { send: unknown }> {
  return {
    send: {
      bot,
      text,
      mentions: [],
      source: "hotkey",
      intent,
      ...(stages.length > 0 ? { stages } : {}),
      ...(bundle ? { context: askBundleText(bundle) } : {}),
      ...(bundle && bundle.window.id !== "" ? { picked: { app: bundle.app.name, pid: bundle.app.pid, window_id: bundle.window.id, title: bundle.window.title } } : {}),
      ...(pick ? { pick } : {}),
      ...(open ? { open: true } : {}),
    },
  };
}

/** An agent, profile, model and effort the small window's bar chose for the hotkey conversation (`DeskThreadSend::pick`). */
export type AskPick = { agent: DeskAgentId | null; model: string | null; effort: string | null; profile?: string | null };

const PICK_STORE = "hide.ask.pick";

/** The bar's choice kept in the page's own storage, so it stays for the next questions; none while never chosen or unreadable. */
export function storedPick(storage: Pick<Storage, "getItem"> | null): AskPick | null {
  try {
    const value = JSON.parse(storage?.getItem(PICK_STORE) ?? "null") as AskPick | null;
    return value && typeof value === "object" && typeof value.agent === "string" ? value : null;
  } catch {
    return null;
  }
}

export function keepPick(storage: Pick<Storage, "setItem"> | null, pick: AskPick): void {
  try {
    storage?.setItem(PICK_STORE, JSON.stringify(pick));
  } catch {
    // A store that cannot be written keeps the choice for this page alone.
  }
}

/**
 * What the hotkey conversation does now, for the host while the operator hid the small window (`AskActivity`): it works
 * while a turn runs or waits for its seat, and it asks with a card of its own (a step hard to undo, the screen, its
 * agent's question), the newest of them; a reply only read as a question, a session's or a mission's ask brings nothing
 * back, since the conversation itself waits on none of them.
 */
export function hotkeyActivity(row: Pick<DeskThreadRow, "number" | "state" | "blocked"> | null, live: boolean, asks: readonly Pick<DeskThreadAsk, "id" | "thread" | "ask" | "since_unix_ms">[]): AskActivity {
  if (row === null) return { working: false, asking: null };
  const working = live || row.state === "thinking" || row.state === "working" || (row.state === "waiting" && row.blocked === null);
  const own = asks.filter((one) => one.thread === row.number && (one.ask.kind === "approval" || one.ask.kind === "bot"));
  const newest = own.reduce<(typeof own)[number] | null>((last, one) => (last === null || one.since_unix_ms > last.since_unix_ms ? one : last), null);
  return { working, asking: newest?.id ?? null };
}
