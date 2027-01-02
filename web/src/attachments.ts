// Terminal attachments (PRD B14, B15, D-02). The browser reads a dropped
// file's bytes or a pasted clipboard image, but it cannot name a path, so the
// bytes go to hided, which stages them and runs the core's
// `terminal_attachment` flow. The caps are hided's and the core's; a refusal
// is one line over the pane, and hided's reason codes become that line here.

import { paneAcceptsInput } from "./deviceReach";
import type { TFunction } from "i18next";
import { dropRefusalText } from "./explorerDropText";
import type { ExplorerDrag } from "./explorerDrag";
import { requestFileBytesWithTotal } from "./fileBytes";
import { useShellStore } from "./store";
import { useUiStore } from "./ui";
import type { DispatchFn } from "./ws";

/** One binary upload frame carries at most this many bytes. */
export const CHUNK_BYTES = 4 * 1024 * 1024;

export type AttachmentInput = { name: string; bytes: Uint8Array };

type Sender = { dispatch: DispatchFn; sendBinary: (bytes: Uint8Array) => void };

let sender: Sender | null = null;
/** The pane a request belongs to, so a refusal names its pane. A refusal
 * arrives after the commit, so entries are kept until one does; the map is
 * capped so a long session cannot grow it without bound. */
const paneByRequest = new Map<string, string>();
const MAX_TRACKED_REQUESTS = 64;

function rememberPane(requestId: string, paneId: string): void {
  paneByRequest.set(requestId, paneId);
  while (paneByRequest.size > MAX_TRACKED_REQUESTS) {
    const oldest = paneByRequest.keys().next().value;
    if (oldest === undefined) break;
    paneByRequest.delete(oldest);
  }
}

export function configureAttachments(value: Sender | null): Sender | null {
  const previous = sender;
  sender = value;
  return previous;
}

/** The Explorer folder each drop batch lands in, so a refusal is drawn under it. Capped like `paneByRequest`. */
const folderByDrop = new Map<string, string>();

export function rememberDrop(batch: string, folder: string): void {
  folderByDrop.set(batch, folder);
  while (folderByDrop.size > MAX_TRACKED_REQUESTS) {
    const oldest = folderByDrop.keys().next().value;
    if (oldest === undefined) break;
    folderByDrop.delete(oldest);
  }
}

/** Uploads one dropped file to hided's staging under `stage`; false when there is no connection to send on. */
export function stageFile(stage: string, file: AttachmentInput): boolean {
  if (!sender) return false;
  const sent = sender.dispatch({
    schema_version: 2,
    kind: "attachment_stage",
    payload: { request_id: stage, name: file.name, size: file.bytes.byteLength, clipboard: false },
  });
  if (sent === false) return false;
  sendChunks(stage, file.bytes);
  return true;
}

/** Commits a staged drop: hided answers a refusal, or the core's operation settles. False when there is no connection. */
export function sendPathImport(payload: Record<string, unknown>): boolean {
  if (!sender) return false;
  sender.dispatch({ schema_version: 2, kind: "path_import", payload });
  return true;
}

/** Composer sends (a thread's input, a Desk message) not answered yet, so hided's refusal of one reaches its composer, not a pane. Capped like `paneByRequest`. */
const composerRequests = new Set<string>();

function rememberComposer(requestId: string): void {
  composerRequests.add(requestId);
  while (composerRequests.size > MAX_TRACKED_REQUESTS) {
    const oldest = composerRequests.values().next().value;
    if (oldest === undefined) break;
    composerRequests.delete(oldest);
  }
}

/**
 * Desk's composer (PRD desk-2-ui B41): stages the files of one message to
 * Desk's agent as a thread input's are, `<request>-<index>` each, and answers
 * the request and stages its Hide Bot post or reply names; `refused` when a cap refuses
 * the files before a byte leaves the page, null when there is no connection.
 * hided's own refusal reaches the composer as `composerRefusal` under the
 * request.
 */
export function stageDeskFiles(files: AttachmentInput[]): { request_id: string; stages: string[] } | { refused: string } | null {
  if (!sender) return null;
  const reason = preflightRefusal(files);
  if (reason) return { refused: reason };
  const requestId = crypto.randomUUID();
  rememberComposer(requestId);
  const stages = files.map((file, index) => {
    const stage = `${requestId}-${index}`;
    stageFile(stage, file);
    return stage;
  });
  return { request_id: requestId, stages };
}

/**
 * A thread's input box (B29): the files stage as an attachment's do, then one
 * `thread_input` names them with the words. Answers the input's request id,
 * which its direct `thread_input_result` settles, the reason a cap refuses the
 * files before a byte leaves the page, or null when there is no connection.
 */
export function submitThreadInput(generation: number, paneId: string, text: string, files: AttachmentInput[]): string | { refused: string } | null {
  if (!sender) return null;
  const requestId = crypto.randomUUID();
  if (files.length > 0) {
    const reason = preflightRefusal(files);
    if (reason) return { refused: reason };
  }
  rememberComposer(requestId);
  const stages: string[] = [];
  for (const [index, file] of files.entries()) {
    const stage = `${requestId}-${index}`;
    if (!stageFile(stage, file)) { composerRequests.delete(requestId); return null; }
    stages.push(stage);
  }
  if (sender.dispatch({ schema_version: 2, kind: "thread_input", payload: { generation, pane_id: paneId, request_id: requestId, text, stages } }) === false) {
    composerRequests.delete(requestId);
    return null;
  }
  return requestId;
}

/** The first instruction with the files' paths before the words, or why there is none (`refusalText`, `inputRefusal`). */
export type AttachedWords = { text: string } | { refused: string };

/** The starts whose files are on their way, by request id. Each ends once: with its words, a refusal, or the connection. */
const waitingWords = new Map<string, (answer: AttachedWords) => void>();

/**
 * The start panel's files: staged as a thread input's are, then one `start_words` asks for the first instruction that
 * names them on the machine `deviceId`. Nothing starts here, so a connection lost before the answer is a plain refusal
 * and the panel can ask again.
 */
export function attachedWords(deviceId: string, text: string, files: AttachmentInput[]): Promise<AttachedWords> {
  const reason = preflightRefusal(files);
  if (reason) return Promise.resolve({ refused: reason });
  const requestId = crypto.randomUUID();
  return new Promise((resolve) => {
    const unsubscribe = useShellStore.subscribe((state) => {
      if (state.connection !== "live") waitingWords.get(requestId)?.({ refused: "forward_failed" });
    });
    waitingWords.set(requestId, (answer) => {
      waitingWords.delete(requestId);
      unsubscribe();
      resolve(answer);
    });
    const stages = files.map((_, index) => `${requestId}-${index}`);
    const sent =
      useShellStore.getState().connection === "live" &&
      files.every((file, index) => stageFile(stages[index]!, file)) &&
      sender?.dispatch({ schema_version: 2, kind: "start_words", payload: { request_id: requestId, device_id: deviceId, text, stages } }) !== false;
    if (!sent) waitingWords.get(requestId)?.({ refused: "forward_failed" });
  });
}

export function receiveStartWords(payload: { request_id: string; text: string }): void {
  waitingWords.get(payload.request_id)?.({ text: payload.text });
}

/**
 * `그대로 보내기` on the strip over a thread's input box: the words the strip shows, submitted where the terminal's
 * input holds them, one `thread_input` with `leftover` and no files. Answers its request id, or null when there is no
 * connection.
 */
export function submitThreadLeftover(generation: number, paneId: string, text: string): string | null {
  if (!sender) return null;
  const requestId = crypto.randomUUID();
  rememberComposer(requestId);
  if (sender.dispatch({ schema_version: 2, kind: "thread_input", payload: { generation, pane_id: paneId, request_id: requestId, text, stages: [], leftover: true } }) === false) {
    composerRequests.delete(requestId);
    return null;
  }
  return requestId;
}

/**
 * `보내기` on a pane's sheet: every answer as one message to the session that asked, one `session_asks_answer`. Answers
 * its request id, which the same `thread_input_result` settles, or null when there is no connection.
 */
export function submitPaneAnswers(paneId: string, session: string, text: string): string | null {
  if (!sender) return null;
  const requestId = crypto.randomUUID();
  rememberComposer(requestId);
  if (sender.dispatch({ schema_version: 2, kind: "session_asks_answer", payload: { pane_id: paneId, session_id: session, request_id: requestId, text } }) === false) {
    composerRequests.delete(requestId);
    return null;
  }
  return requestId;
}

/** `취소` on answers a pane's sheet left waiting: the lines they stand in, answered as `submitPaneAnswers` is; null with no connection. */
export function submitTakeBack(paneId: string, ids: readonly number[]): string | null {
  if (!sender) return null;
  const requestId = crypto.randomUUID();
  rememberComposer(requestId);
  if (sender.dispatch({ schema_version: 2, kind: "session_asks_take_back", payload: { pane_id: paneId, request_id: requestId, ids } }) === false) {
    composerRequests.delete(requestId);
    return null;
  }
  return requestId;
}

/** The one-line text a refusal reason becomes. */
export function refusalText(reason: string, t: TFunction<"translation">): string {
  return fileRefusal(reason, t) ?? t("panes.attachment.refused");
}

/** Why a file was refused, or null for a reason that is no file's. */
export function fileRefusal(reason: string, t: TFunction<"translation">): string | null {
  const mib = (bytes: number) => bytes / (1024 * 1024);
  switch (reason) {
    case "too_large":
      return t("panes.attachment.tooLarge", { limit: mib(MAX_FILE_BYTES) });
    case "batch_too_large":
      return t("panes.attachment.batchTooLarge", { limit: mib(MAX_BATCH_BYTES) });
    case "too_many_files":
      return t("panes.attachment.tooMany", { minimum: 1, maximum: MAX_FILES });
    case "staging_full":
      return t("panes.attachment.stagingFull");
    // The files waiting lines hold, Desk's or a pane's, are at their cap (PRD desk-queue B9).
    case "desk_full":
    case "queue_files_full":
    case "input_full":
      return t("panes.attachment.deskFull");
    case "queue_full":
      return t("desk.queued.full");
    case "invalid_request_id":
      return t("panes.attachment.invalidName");
    case "size_mismatch":
      return t("panes.attachment.sizeMismatch");
    case "unknown_stage":
    case "stage_incomplete":
      return t("panes.attachment.incomplete");
    case "stage_failed":
      return t("panes.attachment.stageFailed");
    case "forward_failed":
      return t("panes.attachment.forwardFailed");
    case "no_pane":
      return t("panes.attachment.noPane");
    case "source_device":
      return t("panes.attachment.sourceDevice");
    // A send whose files the core did not take (a path it cannot quote, a kept file gone).
    case "attachments":
      return t("panes.attachment.refused");
    default:
      return null;
  }
}

export function receiveAttachmentRefusal(payload: { request_id: string; reason: string }): void {
  for (const [id, answer] of waitingWords) {
    if (payload.request_id === id || payload.request_id.startsWith(`${id}-`)) return answer({ refused: payload.reason });
  }
  const thread = [...composerRequests].find((id) => payload.request_id === id || payload.request_id.startsWith(`${id}-`));
  if (thread) {
    composerRequests.delete(thread);
    useShellStore.getState().setComposerRefusal({ request_id: thread, reason: payload.reason });
    return;
  }
  for (const [batch, folder] of folderByDrop) {
    if (payload.request_id !== batch && !payload.request_id.startsWith(`${batch}-`)) continue;
    folderByDrop.delete(batch);
    useUiStore.getState().setExplorerNotice({ path: folder, message: dropRefusalText(payload.reason) });
    return;
  }
  const paneId = paneByRequest.get(payload.request_id);
  for (const key of [...paneByRequest.keys()]) {
    if (key === payload.request_id || key.startsWith(`${payload.request_id}-`)) paneByRequest.delete(key);
  }
  if (paneId) useShellStore.getState().setAttachmentRefusal({ pane_id: paneId, reason: payload.reason });
}

/** One upload frame: a 4-byte big-endian header length, the header JSON, bytes. */
export function frameChunk(requestId: string, offset: number, bytes: Uint8Array, eof: boolean): Uint8Array {
  const header = new TextEncoder().encode(JSON.stringify({ request_id: requestId, offset, eof }));
  const out = new Uint8Array(4 + header.length + bytes.length);
  new DataView(out.buffer).setUint32(0, header.length, false);
  out.set(header, 4);
  out.set(bytes, 4 + header.length);
  return out;
}

function sendChunks(requestId: string, bytes: Uint8Array): void {
  const active = sender;
  if (!active) return;
  let offset = 0;
  do {
    const next = Math.min(offset + CHUNK_BYTES, bytes.length);
    active.sendBinary(frameChunk(requestId, offset, bytes.subarray(offset, next), next >= bytes.length));
    offset = next;
  } while (offset < bytes.length);
}

/**
 * Uploads a batch and commits it: one `terminal_attachment` reaches the core
 * with the staged paths (or, for a clipboard image, none, because the core
 * reads the staged image from its own path).
 */
export function submitAttachments(paneId: string, files: AttachmentInput[], clipboard: boolean): void {
  if (!paneAcceptsInput(paneId)) return;
  stageAttachments(paneId, files, clipboard);
}

function stageAttachments(paneId: string, files: AttachmentInput[], clipboard: boolean): void {
  if (!sender || files.length === 0) return;
  // The caps the daemon enforces, checked before a byte leaves the page: a
  // 2 GiB drop must not be read into memory to be refused.
  const reason = preflightRefusal(files);
  if (reason) {
    useShellStore.getState().setAttachmentRefusal({ pane_id: paneId, reason });
    return;
  }
  const batch = crypto.randomUUID();
  rememberPane(batch, paneId);
  const stages: string[] = [];
  for (const [index, file] of files.entries()) {
    // A clipboard image stages at the one path the core reads it from, so its
    // stage id is the batch id the commit and the readiness report carry.
    const stage = clipboard ? batch : `${batch}-${index}`;
    stages.push(stage);
    rememberPane(stage, paneId);
    sender.dispatch({
      schema_version: 2,
      kind: "attachment_stage",
      payload: { request_id: stage, name: file.name, size: file.bytes.byteLength, clipboard },
    });
    sendChunks(stage, file.bytes);
  }
  sender.dispatch({
    schema_version: 2,
    kind: "attachment_commit",
    payload: {
      request_id: batch,
      pane_id: paneId,
      clipboard,
      stages,
    },
  });
}

/**
 * Reads and stages dropped or pasted files, refusing over-cap ones from
 * `File.size` before any byte is read: a 2 GiB drop must not become an
 * allocation to learn it is over the cap.
 */
export async function submitFiles(paneId: string, files: File[], clipboard: boolean): Promise<void> {
  if (!paneAcceptsInput(paneId)) return;
  // A clipboard paste carries many representations of one image; the first
  // file is the image itself, and the batch cap allows exactly one.
  const list = Array.from(files);
  const selected = clipboard ? list.slice(0, 1) : list;
  const reason = filesRefusal(selected);
  if (reason) {
    useShellStore.getState().setAttachmentRefusal({ pane_id: paneId, reason });
    return;
  }
  stageAttachments(paneId, await readInputs(selected), clipboard);
}

/** One bounded Explorer image read at a time, before the existing staging cap. */
let readingExplorerImage = false;

export async function submitExplorerImage(paneId: string, item: ExplorerDrag): Promise<void> {
  if (!paneAcceptsInput(paneId)) return;
  const state = useShellStore.getState();
  const target = state.rest?.terminal?.panes?.find((pane) => pane.pane_id === paneId);
  if (!target || target.closed || typeof target.transport_generation !== "number" || !Number.isSafeInteger(target.transport_generation) || target.transport_generation < 0) {
    state.setAttachmentRefusal({ pane_id: paneId, reason: "no_pane" });
    return;
  }
  if (readingExplorerImage) {
    state.setAttachmentRefusal({ pane_id: paneId, reason: "staging_full" });
    return;
  }
  readingExplorerImage = true;
  const generation = state.viewGeneration;
  const terminalGeneration = target.transport_generation;
  try {
    const file = await requestFileBytesWithTotal(item.path, { length: MAX_FILE_BYTES + 1 }, { device: item.device, root: item.root });
    if (file.total > MAX_FILE_BYTES) {
      state.setAttachmentRefusal({ pane_id: paneId, reason: "too_large" });
      return;
    }
    const current = useShellStore.getState();
    const pane = current.rest?.terminal?.panes?.find((candidate) => candidate.pane_id === paneId);
    if (current.viewGeneration !== generation || !pane || pane.closed || pane.transport_generation !== terminalGeneration) {
      state.setAttachmentRefusal({ pane_id: paneId, reason: "no_pane" });
      return;
    }
    if (file.bytes.byteLength !== file.total) throw new Error("incomplete_read");
    stageAttachments(paneId, [{ name: safeName(item.path.slice(item.path.lastIndexOf("/") + 1)), bytes: file.bytes }], false);
  } catch {
    state.setAttachmentRefusal({ pane_id: paneId, reason: "stage_failed" });
  } finally {
    readingExplorerImage = false;
  }
}

/** The caps a batch of files fails, read from their sizes alone. */
export function filesRefusal(files: File[]): string | null {
  if (files.length === 0 || files.length > MAX_FILES) return "too_many_files";
  if (files.some((file) => file.size > MAX_FILE_BYTES)) return "too_large";
  const total = files.reduce((sum, file) => sum + file.size, 0);
  if (total > MAX_BATCH_BYTES) return "batch_too_large";
  return null;
}

/** The cap a batch fails, or null when it is within every one of them. */
export function preflightRefusal(files: AttachmentInput[]): string | null {
  if (files.length === 0) return "too_many_files";
  if (files.length > MAX_FILES) return "too_many_files";
  if (files.some((file) => file.bytes.byteLength > MAX_FILE_BYTES)) return "too_large";
  const total = files.reduce((sum, file) => sum + file.bytes.byteLength, 0);
  if (total > MAX_BATCH_BYTES) return "batch_too_large";
  return null;
}

/** The caps the daemon enforces, so the page refuses the same shapes first. */
export const MAX_FILE_BYTES = 20 * 1024 * 1024;
export const MAX_BATCH_BYTES = 40 * 1024 * 1024;
export const MAX_FILES = 8;

/** A name the daemon accepts: one path component, at most 96 bytes. A Finder
 * name outside that shape is staged under a neutral one, not refused. */
export function safeName(name: string): string {
  const byteLength = new TextEncoder().encode(name).length;
  if (name === "" || byteLength > 96) return "attachment.bin";
  if (name === "." || name === ".." || name.includes("/") || name.includes("\\")) return "attachment.bin";
  // `char::is_control` covers both C0 and the C1 range.
  // eslint-disable-next-line no-control-regex
  if (/[\u0000-\u001f\u007f-\u009f]/.test(name)) return "attachment.bin";
  return name;
}

export async function readInputs(files: FileList | File[]): Promise<AttachmentInput[]> {
  const list = Array.from(files);
  return Promise.all(
    list.map(async (file) => ({ name: safeName(file.name), bytes: new Uint8Array(await file.arrayBuffer()) })),
  );
}
