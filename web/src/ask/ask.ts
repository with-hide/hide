// The small window's rules (Ask with a hotkey, mission-156, E1 and E2), over
// what the host hands it (`web/src/hostAsk.ts`): which key does what, what
// the chip says, and what one send carries to the bot's hotkey
// conversation. The page (`AskApp.tsx`) draws them.

import { askBundleText, askElementLabel, type AskBundle, type AskUpdate } from "../hostAsk";
import type { AttachmentInput } from "../attachments";
import type { DeskThreadCall } from "../deskThreadCall";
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

/** The chip's two lines: `<app> · 창`, `<app> · 고른 영역`, or `<app> · <요소>` (I4, Doop ①), then what was read of it, or why nothing was. */
export function targetWords(update: AskUpdate, t: TFunction<"translation">): { name: string; detail: string } {
  let name: string;
  if (update.target.kind === "element" && update.target.element) {
    name = t("ask.target.element", { app: update.target.app, element: askElementLabel(update.target.element, t) });
  } else {
    name = t(update.target.kind === "region" ? "ask.target.region" : "ask.target.window", { app: update.target.app });
  }
  if (update.state === "reading") return { name, detail: t("ask.target.reading") };
  if (update.state === "failed" || !update.bundle) return { name, detail: t(update.failure === "permission" ? "ask.target.permission" : update.failure === "gone" ? "ask.target.gone" : "ask.target.failed") };
  // The text could not be read: the picture stands for the window, and with none either nothing was read (review S8).
  if (update.bundle.completeness.text === "unavailable") return { name, detail: t(update.bundle.image ? "ask.target.pictureOnly" : "ask.target.failed") };
  if (update.target.kind === "element") {
    const snippet = clipSnippet(update.target.element?.snippet || update.bundle.picked?.text || update.bundle.picked?.name || "");
    if (snippet) return { name, detail: t("ask.target.elementQuote", { text: snippet }) };
  }
  const count = update.bundle.pieces.filter((piece) => piece.text.trim() !== "").length;
  return { name, detail: t(update.bundle.image ? "ask.target.read" : "ask.target.readNoPicture", { count }) };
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
 * that conversation (round 2, A2), or none of them when the chip was taken off or nothing was read; `open` brings
 * Hide's windows forward on the conversation once it is taken (⌘Enter).
 */
export function askCall({ bot, text, bundle, stages, intent, open }: { bot: string; text: string; bundle: AskBundle | null; stages: string[]; intent: string; open: boolean }): Extract<DeskThreadCall, { send: unknown }> {
  return {
    send: {
      bot,
      text,
      mentions: [],
      source: "hotkey",
      intent,
      ...(stages.length > 0 ? { stages } : {}),
      ...(bundle ? { context: askBundleText(bundle), picked: { app: bundle.app.name, pid: bundle.app.pid, window_id: bundle.window.id, title: bundle.window.title } } : {}),
      ...(open ? { open: true } : {}),
    },
  };
}
