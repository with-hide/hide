import { beforeAll, beforeEach, describe, expect, it } from "vitest";
import type { TFunction } from "i18next";
import { createInterfaceI18n } from "./i18n/instance";
import {
  configureAttachments,
  filesRefusal,
  frameChunk,
  preflightRefusal,
  receiveAttachmentRefusal,
  refusalText,
  safeName,
  stageDeskFiles,
  submitAttachments,
  submitFiles,
  submitExplorerImage,
  submitThreadInput,
  type AttachmentInput,
} from "./attachments";
import { useShellStore } from "./store";
import { configureFileBytes, receiveBytes } from "./fileBytes";
import type { SnapshotRest, TerminalPane } from "./snapshot";

function pane(pane_id: string, transport_generation = 1): TerminalPane {
  return { pane_id, closed: false, exit_code: null, transport_state: "controlling", transport_message: null, transport_generation, transport_attempt: 0, transport_last_attempt_at_unix_ms: null, transport_exit_category: null, transport_retry_decision: "" };
}

function capture() {
  const events: { kind: string; payload: Record<string, unknown> }[] = [];
  const binaries: Uint8Array[] = [];
  configureAttachments({
    dispatch: (event) => events.push({ kind: event.kind, payload: event.payload }),
    sendBinary: (bytes) => binaries.push(bytes),
  });
  return { events, binaries };
}

function decodeFrame(bytes: Uint8Array): { header: Record<string, unknown>; body: Uint8Array } {
  const length = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength).getUint32(0, false);
  const header = JSON.parse(new TextDecoder().decode(bytes.subarray(4, 4 + length)));
  return { header, body: bytes.subarray(4 + length) };
}

function answerRead(request: Record<string, unknown>, total: number, body = new Uint8Array([9])): void {
  const header = new TextEncoder().encode(JSON.stringify({ type: "file_bytes", request_id: request.request_id, path: request.path, offset: 0, total, eof: true }));
  const frame = new Uint8Array(4 + header.length + body.length);
  new DataView(frame.buffer).setUint32(0, header.length, false);
  frame.set(header, 4);
  frame.set(body, 4 + header.length);
  receiveBytes(frame.buffer);
}

let en: TFunction<"translation">;
let ko: TFunction<"translation">;
beforeAll(async () => {
  en = (await createInterfaceI18n("en")).t;
  ko = (await createInterfaceI18n("ko")).t;
});

describe("attachment upload", () => {
  beforeEach(() => {
    useShellStore.setState({ attachmentRefusal: null, rest: { terminal: { panes: [pane("pane-1"), pane("pane-2")] } } });
  });

  it("frames a chunk with its header and bytes", () => {
    const frame = frameChunk("stage-1", 42, new Uint8Array([1, 2]), true);
    const { header, body } = decodeFrame(frame);
    expect(header).toEqual({ request_id: "stage-1", offset: 42, eof: true });
    expect(Array.from(body)).toEqual([1, 2]);
  });

  it("stages each file, sends its bytes, then commits the batch", () => {
    const { events, binaries } = capture();
    submitAttachments("pane-1", [{ name: "shot.png", bytes: new Uint8Array([9, 9, 9]) }], false);
    expect(events.map((event) => event.kind)).toEqual(["attachment_stage", "attachment_commit"]);
    expect(events[0]!.payload).toMatchObject({ name: "shot.png", size: 3, clipboard: false });
    expect(events[1]!.payload).toMatchObject({ pane_id: "pane-1", clipboard: false });
    expect(Array.isArray(events[1]!.payload.stages)).toBe(true);
    const { header, body } = decodeFrame(binaries[0]!);
    expect(header).toMatchObject({ offset: 0, eof: true });
    expect(Array.from(body)).toEqual([9, 9, 9]);
  });

  it("stages a clipboard image under the batch id the core reads it from", () => {
    const { events } = capture();
    submitAttachments("pane-2", [{ name: "shot.png", bytes: new Uint8Array([1]) }], true);
    const stage = events[0]!.payload.request_id as string;
    expect(stage).toBe(events[1]!.payload.request_id);
    expect(events[0]!.payload).toMatchObject({ clipboard: true });
  });

  it("reads Explorer images from their owning checkout within the attachment byte cap", async () => {
    const { events, binaries } = capture();
    const reads: Record<string, unknown>[] = [];
    configureFileBytes((event) => { reads.push(event.payload); });
    const item = { path: "/project/shot.png", directory: false, device: "device-1", root: "/project" };
    const accepted = submitExplorerImage("pane-1", item);
    expect(reads[0]).toMatchObject({ path: item.path, device_id: "device-1", root: "/project", length: 20 * 1024 * 1024 + 1 });
    answerRead(reads[0]!, 1);
    await accepted;
    expect(events[0]?.payload).toMatchObject({ name: "shot.png", clipboard: false });
    expect(events[1]?.payload).toMatchObject({ pane_id: "pane-1" });
    expect(decodeFrame(binaries[0]!).body).toEqual(new Uint8Array([9]));
    const count = events.length;
    const oversized = submitExplorerImage("pane-1", item);
    answerRead(reads[1]!, 20 * 1024 * 1024 + 1);
    await oversized;
    expect(events).toHaveLength(count);
    expect(useShellStore.getState().attachmentRefusal?.reason).toBe("too_large");
  });

  it("refuses concurrent Explorer reads and discards an image when the connection generation changes", async () => {
    const { events } = capture();
    const reads: Record<string, unknown>[] = [];
    configureFileBytes((event) => { reads.push(event.payload); });
    const item = { path: "/project/shot.png", directory: false, device: "device-1", root: "/project" };
    const pending = submitExplorerImage("pane-1", item);
    await submitExplorerImage("pane-2", item);
    expect(reads).toHaveLength(1);
    expect(useShellStore.getState().attachmentRefusal).toEqual({ pane_id: "pane-2", reason: "staging_full" });
    useShellStore.setState({ viewGeneration: useShellStore.getState().viewGeneration + 1 });
    answerRead(reads[0]!, 1);
    await pending;
    expect(events).toHaveLength(0);
    expect(useShellStore.getState().attachmentRefusal).toEqual({ pane_id: "pane-1", reason: "no_pane" });
    const retry = submitExplorerImage("pane-1", item);
    answerRead(reads[1]!, 1);
    await retry;
    expect(events.at(-1)?.kind).toBe("attachment_commit");
  });

  it.each([
    { panes: [] },
    { panes: [{ ...pane("pane-1"), closed: true }] },
    { panes: [{ ...pane("pane-1"), transport_generation: undefined as never }] },
    { panes: [pane("pane-1", -1)] },
  ])("refuses an Explorer image before reading when its target is unavailable (%j)", async ({ panes }) => {
    const { events } = capture();
    const reads: Record<string, unknown>[] = [];
    configureFileBytes((event) => { reads.push(event.payload); });
    useShellStore.setState({ rest: { terminal: { panes } } });
    await submitExplorerImage("pane-1", { path: "/project/shot.png", directory: false, device: "device-1", root: "/project" });
    expect(reads).toHaveLength(0);
    expect(events).toHaveLength(0);
    expect(useShellStore.getState().attachmentRefusal).toEqual({ pane_id: "pane-1", reason: "no_pane" });
  });

  it.each([{ panes: [] }, { panes: [{ ...pane("pane-1"), closed: true }] }, { panes: [pane("pane-1", 2)] }])("discards an Explorer image when its original terminal disappears, closes or reconnects (%j)", async ({ panes }) => {
    const { events } = capture();
    const reads: Record<string, unknown>[] = [];
    configureFileBytes((event) => { reads.push(event.payload); });
    const pending = submitExplorerImage("pane-1", { path: "/project/shot.png", directory: false, device: "device-1", root: "/project" });
    expect(reads).toHaveLength(1);
    useShellStore.setState({ rest: { terminal: { panes } } });
    answerRead(reads[0]!, 1);
    await pending;
    expect(events).toHaveLength(0);
    expect(useShellStore.getState().attachmentRefusal).toEqual({ pane_id: "pane-1", reason: "no_pane" });
  });

  it("refuses a batch past the daemon's caps before uploading it", () => {
    const bytes = (size: number): AttachmentInput => ({ name: "x", bytes: new Uint8Array(size) });
    expect(preflightRefusal([bytes(1)])).toBeNull();
    expect(preflightRefusal([bytes(20 * 1024 * 1024 + 1)])).toBe("too_large");
    expect(preflightRefusal(Array.from({ length: 65 }, () => bytes(1)))).toBe("too_many_files");
    expect(preflightRefusal([bytes(20 * 1024 * 1024), bytes(20 * 1024 * 1024), bytes(1)])).toBe("batch_too_large");
  });

  it("refuses an over-cap drop from the file sizes before reading it", () => {
    const sized = (size: number) => {
      const value = new File([new Uint8Array(0)], "x", { type: "application/octet-stream" });
      Object.defineProperty(value, "size", { value: size });
      return value;
    };
    expect(filesRefusal([sized(1)])).toBeNull();
    expect(filesRefusal([sized(20 * 1024 * 1024 + 1)])).toBe("too_large");
    expect(filesRefusal(Array.from({ length: 65 }, () => sized(1)))).toBe("too_many_files");
    expect(filesRefusal([sized(20 * 1024 * 1024), sized(20 * 1024 * 1024), sized(1)])).toBe("batch_too_large");
  });

  it("routes a refusal to the pane the request belonged to", () => {
    const { events } = capture();
    submitAttachments("pane-9", [{ name: "shot.png", bytes: new Uint8Array([1]) }], true);
    const stage = events[0]!.payload.request_id as string;
    receiveAttachmentRefusal({ request_id: stage, reason: "too_large" });
    expect(useShellStore.getState().attachmentRefusal).toEqual({ pane_id: "pane-9", reason: "too_large" });
  });

  it("stages a name the daemon will accept, else a neutral one", () => {
    expect(safeName("shot.png")).toBe("shot.png");
    expect(safeName("")).toBe("attachment.bin");
    expect(safeName("..")).toBe("attachment.bin");
    expect(safeName("a/b")).toBe("attachment.bin");
    expect(safeName("a\\b")).toBe("attachment.bin");
    expect(safeName("a".repeat(97))).toBe("attachment.bin");
    expect(safeName("a\u0085b")).toBe("attachment.bin");
  });

  it("turns a reason into one line", () => {
    expect(refusalText("too_large", en)).toContain("20 MiB");
    expect(refusalText("batch_too_large", en)).toContain("40 MiB");
    expect(refusalText("too_many_files", en)).toContain("1 and 64");
    expect(refusalText("staging_full", en)).toContain("being prepared");
    expect(refusalText("desk_full", en)).toContain("waiting to be sent");
    expect(refusalText("size_mismatch", en)).toContain("changed");
    expect(refusalText("wat", en)).toBe("The attachment was refused.");
  });

  it("states the daemon's caps in the chosen language", () => {
    expect(refusalText("too_large", ko)).toBe("파일 하나가 첨부 한도 20 MiB를 넘어요.");
    expect(refusalText("too_many_files", ko)).toBe("일반 파일을 1개에서 64개까지 선택하세요.");
  });
});

describe("thread input (B29)", () => {
  beforeEach(() => {
    useShellStore.setState({ attachmentRefusal: null, composerRefusal: null });
  });

  it("does not admit a thread send when the socket declines its stage or commit", () => {
    const file = { name: "keep.png", bytes: new Uint8Array([1]) };
    const binaries: Uint8Array[] = [];
    const events: string[] = [];
    configureAttachments({ dispatch: (event) => { events.push(event.kind); return false; }, sendBinary: (bytes) => binaries.push(bytes) });
    expect(submitThreadInput(3, "w1:p1", "keep these words", [file])).toBeNull();
    expect(events).toEqual(["attachment_stage"]);
    expect(binaries).toEqual([]);
    expect(submitThreadInput(3, "w1:p1", "keep these words", [])).toBeNull();
  });

  it("stages each file under the input's id, then names the stages with the words", () => {
    const { events, binaries } = capture();
    const requestId = submitThreadInput(3, "w1:p1", "이거 봐줘", [{ name: "shot.png", bytes: new Uint8Array([1, 2]) }]);
    expect(requestId).toMatch(/^[0-9a-f-]{36}$/);
    expect(events.map((event) => event.kind)).toEqual(["attachment_stage", "thread_input"]);
    expect(events.map((event) => event.payload)).toEqual([
      { request_id: `${requestId}-0`, name: "shot.png", size: 2, clipboard: false },
      { generation: 3, pane_id: "w1:p1", request_id: requestId, text: "이거 봐줘", stages: [`${requestId}-0`] },
    ]);
    expect(binaries).toHaveLength(1);
  });

  it("answers hided's refusal of an input to its thread, never to a pane", () => {
    capture();
    const requestId = submitThreadInput(3, "w1:p1", "봐줘", [{ name: "a.png", bytes: new Uint8Array([1]) }]) as string;
    receiveAttachmentRefusal({ request_id: `${requestId}-0`, reason: "staging_full" });
    expect(useShellStore.getState().composerRefusal).toEqual({ request_id: requestId, reason: "staging_full" });
    expect(useShellStore.getState().attachmentRefusal).toBeNull();
  });

  it("refuses files over the cap before a byte leaves the page", () => {
    const { events } = capture();
    const big = { name: "big.bin", bytes: new Uint8Array(21 * 1024 * 1024) };
    expect(submitThreadInput(3, "w1:p1", "", [big])).toEqual({ refused: "too_large" });
    expect(events).toEqual([]);
  });
});

describe("a Desk message's files (desk-2-ui B41, B42)", () => {
  beforeEach(() => {
    useShellStore.setState({ attachmentRefusal: null, composerRefusal: null });
  });

  it("stages each file under the message's id for a Hide Bot post or reply to name", () => {
    const { events, binaries } = capture();
    const staged = stageDeskFiles([{ name: "끊김.png", bytes: new Uint8Array([1, 2, 3]) }, { name: "log.txt", bytes: new Uint8Array([4]) }]);
    if (!staged || "refused" in staged) throw new Error("expected the files staged");
    expect(staged.request_id).toMatch(/^[0-9a-f-]{36}$/);
    expect(staged.stages).toEqual([`${staged.request_id}-0`, `${staged.request_id}-1`]);
    expect(events).toEqual([
      { kind: "attachment_stage", payload: { request_id: `${staged.request_id}-0`, name: "끊김.png", size: 3, clipboard: false } },
      { kind: "attachment_stage", payload: { request_id: `${staged.request_id}-1`, name: "log.txt", size: 1, clipboard: false } },
    ]);
    expect(binaries.map((frame) => [...decodeFrame(frame).body])).toEqual([[1, 2, 3], [4]]);
    receiveAttachmentRefusal({ request_id: `${staged.request_id}-1`, reason: "staging_full" });
    expect(useShellStore.getState().composerRefusal).toEqual({ request_id: staged.request_id, reason: "staging_full" });
  });

  it("refuses a file past 20 MiB before a byte leaves the page, and takes one at 20 MiB", () => {
    const { events } = capture();
    expect(stageDeskFiles([{ name: "big.zip", bytes: new Uint8Array(20 * 1024 * 1024 + 1) }])).toEqual({ refused: "too_large" });
    expect(events).toEqual([]);
    const staged = stageDeskFiles([{ name: "edge.zip", bytes: new Uint8Array(20 * 1024 * 1024) }]);
    expect(staged && "stages" in staged ? staged.stages : null).toHaveLength(1);
  });
});


it("an already offline device pane neither reads nor stages dropped or pasted files", async () => {
  const paneId = "remote:other:pane:w1:p1";
  const { events, binaries } = capture();
  const reads: string[] = [];
  useShellStore.setState({ attachmentRefusal: null, rest: { status: { remote: [{ target_id: "other", state: "stale", session: {
    agents: [{ pane_id: paneId, device_id: "other", device_pane_id: "w1:p1" }], workspaces: [],
  } }] } } as unknown as SnapshotRest });
  const file = { name: "photo.png", size: 1, arrayBuffer: async () => { reads.push("file"); return new ArrayBuffer(1); } } as File;
  await submitFiles(paneId, [file], false);
  await submitFiles(paneId, [file], true);
  submitAttachments(paneId, [{ name: "photo.png", bytes: new Uint8Array([9]) }], true);
  await submitExplorerImage(paneId, { path: "/work/photo.png", device: "other", root: "/work" } as Parameters<typeof submitExplorerImage>[1]);
  expect(reads).toEqual([]);
  expect(events).toEqual([]);
  expect(binaries).toEqual([]);
  expect(useShellStore.getState().attachmentRefusal).toBeNull();
});


it("a file accepted before the page learns it is offline still reaches staging after its read", async () => {
  const paneId = "remote:other:pane:w1:p1";
  const { events, binaries } = capture();
  const remote = { target_id: "other", state: "connected", session: {
    agents: [{ pane_id: paneId, device_id: "other", device_pane_id: "w1:p1" }], workspaces: [],
  } };
  useShellStore.setState({ attachmentRefusal: null, rest: { status: { remote: [remote] } } as unknown as SnapshotRest });
  let finishRead!: (bytes: ArrayBuffer) => void;
  const file = { name: "photo.png", size: 1, arrayBuffer: () => new Promise<ArrayBuffer>((resolve) => { finishRead = resolve; }) } as File;
  const accepted = submitFiles(paneId, [file], false);
  useShellStore.setState({ rest: { status: { remote: [{ ...remote, state: "stale" }] } } as unknown as SnapshotRest });
  finishRead(new Uint8Array([9]).buffer);
  await accepted;
  expect(events.map((event) => event.kind)).toEqual(["attachment_stage", "attachment_commit"]);
  expect(events[1]!.payload.pane_id).toBe(paneId);
  expect(decodeFrame(binaries[0]!).body).toEqual(new Uint8Array([9]));
});
