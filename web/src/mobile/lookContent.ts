// What the phone makes of one View's content (PRD mobile-companion-ui B13-B19, B23, D-10): the chunks hided
// sends under a flow-controlled window put back into text or an image, and the states that are not content.
// Pure, so every rule is tested without a socket (hided/src/mobile/looks.rs is the sending side).

import { patchLines, type PatchLine } from "../editor/patch";
import type { LookFile, LookHead, LookPageReason, LookResultState } from "./protocol";

/** The caps hided enforces (D-10); a head that claims more is refused, so the phone never holds more than a cap. */
export const LOOK_TEXT_CAP = 1024 * 1024;
export const LOOK_IMAGE_CAP = 10 * 1024 * 1024;
/** More chunks than the largest cap can make, at the smallest chunk hided may use. */
const MAX_CHUNKS = 1024;

/** What the viewer draws for one View: the transfer's progress, its content, or the reason there is none. */
export type LookContent =
  | { state: "loading" }
  | { state: "text"; markdown: boolean; text: string; truncated: boolean }
  | { state: "image"; url: string; size: number }
  /** `list` names the list to a `look_code`; `opened` is the place in `files` of the file the View was opened on, null when it is not
   * among them and absent when the computer did not say (`openedFile`); `code` holds the lines asked of its files, by their place in `files`. */
  | { state: "changes"; list: string; files: LookFile[]; opened?: number | null; count: number; added: number; removed: number; code: Record<number, LookContent> }
  /** A changed file's lines, as the desktop's diff numbers them; `cut` when the diff went past the computer's cap. None for a rename or a mode. */
  | { state: "code"; lines: PatchLine[]; cut: boolean }
  /** A changed file with no lines. */
  | { state: "binary" }
  /** A page the desktop app showed, as it looked when its device took it (B20). */
  | { state: "shot"; url: string; size: number; address: string; takenAt: number; takenBy: string }
  /** An HTML file of a checkout as one document, the files it names folded in, drawn in the sandboxed frame. */
  | { state: "html"; document: string; size: number }
  | { state: "pdf"; bytes: Uint8Array; size: number }
  /** A page whose screen cannot be taken now: its address and why when the operator can act on it, and refresh still works (B21). */
  | { state: "page"; url: string; reason: LookPageReason | null }
  /** A page on the internet, reached by paging to it: its address and the press that opens it, never read from the computer. */
  | { state: "web"; url: string; viewId: string }
  /** Nothing the phone can show: a video, another binary (B19). */
  | { state: "other" }
  | { state: "too_large" }
  /** The computer's day for Views has no room left for this one until `opensAt`; the conversation goes on. */
  | { state: "budget_spent"; opensAt: number | null }
  /** The change list is not the one the computer sent last: its files are asked again from a new read of it. */
  | { state: "list_changed" }
  /** The pull request's head is not the commit its file was asked for any more: the card is read again and the file with it. */
  | { state: "head_moved" }
  /** The View is not open any more (B27). */
  | { state: "closed" }
  | { state: "device_unreachable" }
  /** The file is gone since its View opened, or outside every checkout: its reason alone, since reading it again cannot help. */
  | { state: "not_found" }
  | { state: "outside_roots" }
  /** A file outside every checkout that the desktop app no longer holds an opening for, became a link or a folder, or has no app to read it. */
  | { state: "grant_expired" }
  | { state: "file_replaced" }
  | { state: "no_window" }
  /** The computer turned the read away and asking again cannot change that (no retry). `update`: an older Hide there reads only
   * the Views of an agent still in its list (`gone`), so its reason is to update Hide on that computer; this build's own refusal
   * (a phone no longer let in, a request it cannot take) has no such reason. */
  | { state: "refused"; update: boolean }
  /** A read that was cut off or that the computer could not answer now: the one state with a retry (B23). */
  | { state: "failed" };

/** The file of a change list its View was opened on, which stands unfolded: the first one from a computer, or in a copy, from before `opened`. */
export function openedFile(list: Extract<LookContent, { state: "changes" }>): { file: LookFile; at: number } | null {
  const at = list.opened === undefined ? 0 : list.opened;
  const file = at === null ? undefined : list.files[at];
  return file && at !== null ? { file, at } : null;
}

/** Whether two reads drew the same thing, so the one on screen can stay; a change list is always the newer, whose files are asked by it. */
export function sameContent(a: LookContent, b: LookContent): boolean {
  if (a.state === "text" && b.state === "text") return a.text === b.text && a.markdown === b.markdown && a.truncated === b.truncated;
  if (a.state === "image" && b.state === "image") return a.url === b.url;
  if (a.state === "html" && b.state === "html") return a.document === b.document;
  if (a.state === "pdf" && b.state === "pdf") return a.bytes.length === b.bytes.length && a.bytes.every((byte, at) => byte === b.bytes[at]);
  return false;
}

const PAGE_REASONS: readonly LookPageReason[] = ["no_window", "window_elsewhere", "not_drawn"];

/**
 * The state a `look_result` stands for. A refusal, and an older computer's `gone` for an agent that left its list, is `refused`:
 * reading again cannot help. `unavailable` (the computer could not answer now), `failed` and a state a later computer sends that
 * this bundle does not know are a failed read, which may be tried again.
 */
export function resultContent(state: LookResultState, url: string | undefined, reason?: string, opensAt?: number): LookContent {
  switch (state) {
    case "budget_spent":
      return { state, opensAt: opensAt ?? null };
    case "page":
      // A reason a later computer sends that this bundle does not know is the plain "cannot be taken now".
      return { state: "page", url: url ?? "", reason: PAGE_REASONS.find((known) => known === reason) ?? null };
    case "other":
    case "binary":
    case "list_changed":
    case "head_moved":
    case "too_large":
    case "closed":
    case "device_unreachable":
    case "not_found":
    case "outside_roots":
    case "grant_expired":
    case "file_replaced":
    case "no_window":
      return { state };
    case "refused":
      return { state: "refused", update: false };
    case "gone":
      return { state: "refused", update: true };
    default:
      return { state: "failed" };
  }
}

/** The chunks of one read as they arrive, in order. */
export type Assembly = {
  requestId: string;
  viewId: string;
  mode: LookHead["mode"];
  /** A page's address, when it was taken and by which device; null for any other read. */
  page: { address: string; takenAt: number; takenBy: string } | null;
  size: number;
  truncated: boolean;
  chunks: number;
  parts: string[];
  /** Bytes received so far, counted from the base64 text. */
  bytes: number;
};

/** The bytes a base64 text carries. */
function decodedLength(data: string): number {
  const padding = data.endsWith("==") ? 2 : data.endsWith("=") ? 1 : 0;
  return Math.floor((data.length * 3) / 4) - padding;
}

/** Starts a read from its head; null when the head claims more than its cap or contradicts itself. */
export function beginAssembly(head: LookHead): Assembly | null {
  const cap = head.mode === "text" || head.mode === "markdown" || head.mode === "diff" ? LOOK_TEXT_CAP : LOOK_IMAGE_CAP;
  const sane = Number.isSafeInteger(head.size) && head.size >= 0 && head.size <= cap && Number.isSafeInteger(head.chunks) && head.chunks >= 0 && head.chunks <= MAX_CHUNKS;
  if (!sane || (head.size === 0) !== (head.chunks === 0)) return null;
  // A screenshot says when and by whom it was taken, or it is not one.
  const page = head.mode === "page" ? pageFacts(head) : null;
  if (head.mode === "page" && !page) return null;
  return { requestId: head.request_id, viewId: head.view_id, mode: head.mode, page, size: head.size, truncated: head.truncated, chunks: head.chunks, parts: [], bytes: 0 };
}

function pageFacts(head: LookHead): Assembly["page"] {
  const { url, taken_at: takenAt, taken_by: takenBy } = head;
  return typeof url === "string" && Number.isSafeInteger(takenAt) && typeof takenBy === "string" ? { address: url, takenAt: takenAt as number, takenBy } : null;
}

/** Takes the next chunk; null when it is out of order or the read already holds more than its head said. */
export function addChunk(assembly: Assembly, seq: number, data: string): Assembly | null {
  if (seq !== assembly.parts.length || seq >= assembly.chunks) return null;
  const bytes = assembly.bytes + decodedLength(data);
  if (bytes > assembly.size) return null;
  return { ...assembly, parts: [...assembly.parts, data], bytes };
}

function bytesOf(parts: readonly string[]): Uint8Array {
  const pieces = parts.map((part) => Uint8Array.from(atob(part), (char) => char.charCodeAt(0)));
  const whole = new Uint8Array(pieces.reduce((sum, piece) => sum + piece.length, 0));
  let at = 0;
  for (const piece of pieces) {
    whole.set(piece, at);
    at += piece.length;
  }
  return whole;
}

/** A vector image is text: `<svg` near its start, after an optional BOM, XML declaration or comment. */
function isSvg(bytes: Uint8Array): boolean {
  const head = String.fromCharCode(...bytes.slice(0, 512)).replace(/^\uFEFF|^\xEF\xBB\xBF/, "").trimStart();
  return (head.startsWith("<svg") || head.startsWith("<?xml") || head.startsWith("<!--")) && head.includes("<svg");
}

/** A PDF names itself in its first kilobyte, where its readers look for it. */
function isPdf(bytes: Uint8Array): boolean {
  return String.fromCharCode(...bytes.subarray(0, 1024)).includes("%PDF-");
}

const IMAGE_SIGNATURES: readonly { mime: string; matches: (bytes: Uint8Array) => boolean }[] = [
  { mime: "image/png", matches: (b) => b[0] === 0x89 && b[1] === 0x50 && b[2] === 0x4e && b[3] === 0x47 },
  { mime: "image/jpeg", matches: (b) => b[0] === 0xff && b[1] === 0xd8 && b[2] === 0xff },
  { mime: "image/gif", matches: (b) => b[0] === 0x47 && b[1] === 0x49 && b[2] === 0x46 && b[3] === 0x38 },
  { mime: "image/webp", matches: (b) => b[0] === 0x52 && b[1] === 0x49 && b[2] === 0x46 && b[3] === 0x46 && b[8] === 0x57 && b[9] === 0x45 && b[10] === 0x42 && b[11] === 0x50 },
  { mime: "image/bmp", matches: (b) => b[0] === 0x42 && b[1] === 0x4d },
  { mime: "image/svg+xml", matches: isSvg },
  { mime: "image/avif", matches: (b) => b[4] === 0x66 && b[5] === 0x74 && b[6] === 0x79 && b[7] === 0x70 && b[8] === 0x61 && b[9] === 0x76 && b[10] === 0x69 && b[11] === 0x66 },
];

/**
 * The finished read as content, or null when the bytes are not what the head said: a short read, an image whose first bytes
 * name no format the phone draws, or a PDF that is none. The image is a `data:` address, which the phone's content policy already allows.
 */
export function finishAssembly(assembly: Assembly): LookContent | null {
  if (assembly.parts.length !== assembly.chunks || assembly.bytes !== assembly.size) return null;
  if (assembly.mode === "image" || assembly.mode === "page") {
    const mime = IMAGE_SIGNATURES.find((candidate) => candidate.matches(bytesOf(assembly.parts.slice(0, 1))))?.mime;
    if (!mime) return null;
    // Each chunk holds whole base64 groups, so the parts join into one valid text.
    const url = `data:${mime};base64,${assembly.parts.join("")}`;
    return assembly.page ? { state: "shot", url, size: assembly.size, ...assembly.page } : { state: "image", url, size: assembly.size };
  }
  const bytes = bytesOf(assembly.parts);
  if (assembly.mode === "pdf") return isPdf(bytes) ? { state: "pdf", bytes, size: assembly.size } : null;
  const text = new TextDecoder("utf-8").decode(bytes);
  if (assembly.mode === "diff") return { state: "code", lines: patchLines(text), cut: assembly.truncated };
  if (assembly.mode === "html") return { state: "html", document: text, size: assembly.size };
  // The cap may cut a character in two; the half is not shown.
  return { state: "text", markdown: assembly.mode === "markdown", text: assembly.truncated ? text.replace(/�+$/, "") : text, truncated: assembly.truncated };
}

/**
 * A finished read of an image as its bytes, typed by the format its first bytes name, for a part that draws it from a `Blob`
 * (a kept picture, `stills.ts`); null when the read is short or names no format the phone draws, as `finishAssembly` refuses.
 */
export function assemblyImage(assembly: Assembly): Blob | null {
  const image = assemblyPicture(assembly);
  return image ? new Blob([image.bytes as BlobPart], { type: image.mime }) : null;
}

/** A whole image's bytes and the type its signature says, or null for anything else. */
export function assemblyPicture(assembly: Assembly): { bytes: Uint8Array; mime: string } | null {
  if (assembly.mode !== "image" || assembly.parts.length !== assembly.chunks || assembly.bytes !== assembly.size) return null;
  const bytes = bytesOf(assembly.parts);
  const mime = IMAGE_SIGNATURES.find((candidate) => candidate.matches(bytes))?.mime;
  return mime ? { bytes, mime } : null;
}

/** One row of a changed file as the phone draws it: a line under the one number it has, the unchanged lines between two hunks by how many, or that a side ends without a line break. */
export type DiffRow =
  | { kind: "line"; change: "added" | "removed" | "context"; number: number; text: string }
  | { kind: "gap"; count: number }
  | { kind: "no_newline" };

/**
 * A diff's lines as the phone's one number column draws them (frame ②): a removed line under its old number, any other under its new
 * one, its sign off its words, and between two hunks how many lines did not change, which the diff leaves out.
 */
export function diffRows(lines: readonly PatchLine[]): DiffRow[] {
  const rows: DiffRow[] = [];
  /** The new side's line after the last hunk; null before the first, whose lines above say nothing of a change. */
  let after: number | null = null;
  for (const line of lines) {
    if (line.kind === "hunk") {
      const side = /\+(\d+)(?:,(\d+))? @@/.exec(line.text);
      if (!side) continue;
      const count = side[2] === undefined ? 1 : Number(side[2]);
      // A side with no lines names the line before the place.
      const start = Number(side[1]) + (count === 0 ? 1 : 0);
      if (after !== null && start > after) rows.push({ kind: "gap", count: start - after });
      after = start + count;
      continue;
    }
    if (line.kind === "meta") {
      rows.push({ kind: "no_newline" });
      continue;
    }
    const number = line.kind === "removed" ? line.oldLine : line.newLine;
    if (line.kind === "header" || number === null) continue;
    rows.push({ kind: "line", change: line.kind, number, text: line.text.slice(1) });
  }
  return rows;
}

/** The folder and the file name of a changed file's path: `hide-platform/src/path.rs` is `path.rs` in `hide-platform/src`. */
export function splitPath(path: string): { name: string; folder: string } {
  const slash = path.lastIndexOf("/");
  return slash < 0 ? { name: path, folder: "" } : { name: path.slice(slash + 1), folder: path.slice(0, slash) };
}

/** How a changed file's counts read (B14): counted, a binary hided found git cannot count, or a new file left uncounted (only its 새 파일 chip shows). */
export function countState(file: LookFile): "counted" | "binary" | "uncounted" {
  if (file.binary) return "binary";
  return file.added === null && file.removed === null ? "uncounted" : "counted";
}

/** The most an image zooms to. */
export const MAX_ZOOM = 8;

/** The scale after two fingers moved apart or together by `ratio`: never smaller than the fitted image. */
export function zoomBy(scale: number, ratio: number): number {
  return Math.min(MAX_ZOOM, Math.max(1, scale * ratio));
}

/** A zoomed image moves only as far as its edge reaches the frame's edge, along an axis `extent` long. */
export function clampOffset(offset: number, scale: number, extent: number): number {
  const room = (extent * (scale - 1)) / 2;
  return Math.max(-room, Math.min(room, offset));
}
